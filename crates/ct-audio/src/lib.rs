//! Audio output and audio effects.
//!
//! [`dsp`] holds the effects (fades, noise removal, dynamics, loudness, ducking).
//! [`open_default_output`] returns two halves:
//! - [`AudioOutput`] owns the device stream (stays on the creating thread) and exposes
//!   the playback clock;
//! - [`AudioSink`] is handed to a decoder/mixer thread that pushes interleaved stereo
//!   `f32` samples into a lock-free ring buffer.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};

pub mod alignment;
pub mod dsp;
mod output_format;
pub mod silence;
pub mod spectrum;

/// Channel count produced by the engine (interleaved L, R).
pub const ENGINE_CHANNELS: u16 = 2;

/// Ring buffer length in seconds; bounds latency after seeking and memory use.
const BUFFER_SECONDS: f32 = 0.5;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("no audio output device available")]
    NoDevice,
    #[error("audio device error: {0}")]
    Device(String),
}

/// State shared between the device callback, the output and the sink.
pub struct Shared {
    sample_rate: u32,
    device_channels: u16,
    paused: AtomicBool,
    volume_bits: AtomicU32,
    /// Frames that reached the device (excluding discarded ones).
    played: AtomicU64,
    /// Frames removed from the ring buffer (played or discarded).
    consumed: AtomicU64,
    /// Frames before this index are dropped instead of played (used after seeks).
    discard_until: AtomicU64,
}

impl Shared {
    fn new(sample_rate: u32, device_channels: u16) -> Self {
        Self {
            sample_rate,
            device_channels: device_channels.max(1),
            paused: AtomicBool::new(true),
            volume_bits: AtomicU32::new(1.0f32.to_bits()),
            played: AtomicU64::new(0),
            consumed: AtomicU64::new(0),
            discard_until: AtomicU64::new(0),
        }
    }
}

/// Device stream and playback clock. Not `Send` on every platform: keep it on the UI thread.
pub struct AudioOutput {
    _stream: Option<cpal::Stream>,
    shared: Arc<Shared>,
}

impl AudioOutput {
    pub fn sample_rate(&self) -> u32 {
        self.shared.sample_rate
    }

    /// Frames that have been handed to the device since the output was opened.
    pub fn played_frames(&self) -> u64 {
        self.shared.played.load(Ordering::Acquire)
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Release);
    }

    pub fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::Acquire)
    }

    pub fn set_volume(&self, volume: f32) {
        self.shared
            .volume_bits
            .store(volume.max(0.0).to_bits(), Ordering::Relaxed);
    }
}

/// Producer half: push interleaved stereo samples.
pub struct AudioSink {
    producer: rtrb::Producer<f32>,
    shared: Arc<Shared>,
    /// Frames pushed so far.
    pushed: u64,
}

impl AudioSink {
    pub fn sample_rate(&self) -> u32 {
        self.shared.sample_rate
    }

    /// Room in the ring buffer, in frames.
    pub fn free_frames(&self) -> usize {
        self.producer.slots() / ENGINE_CHANNELS as usize
    }

    /// Pushes as many whole frames as fit; returns the number of frames written.
    pub fn push(&mut self, samples: &[f32]) -> usize {
        let frames = (samples.len() / ENGINE_CHANNELS as usize).min(self.free_frames());
        let count = frames * ENGINE_CHANNELS as usize;
        if count == 0 {
            return 0;
        }
        if let Ok(mut chunk) = self.producer.write_chunk_uninit(count) {
            let (a, b) = chunk.as_mut_slices();
            for (slot, value) in a.iter_mut().chain(b.iter_mut()).zip(&samples[..count]) {
                slot.write(*value);
            }
            // SAFETY: all `count` slots were initialized in the loop above.
            unsafe { chunk.commit_all() };
        }
        self.pushed += frames as u64;
        frames
    }

    /// Drops everything pushed so far (it will not be played).
    pub fn clear(&mut self) {
        self.shared
            .discard_until
            .store(self.pushed, Ordering::Release);
    }

    /// Whether the output is paused (what is buffered waits to be played).
    pub fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::Acquire)
    }

    /// Frames pushed that have been neither played nor dropped yet.
    pub fn buffered_frames(&self) -> u64 {
        let consumed = self.shared.consumed.load(Ordering::Acquire);
        let discarded = self.shared.discard_until.load(Ordering::Acquire);
        self.pushed.saturating_sub(consumed.max(discarded))
    }
}

/// Opens the system's default output device in its preferred format.
pub fn open_default_output() -> Result<(AudioOutput, AudioSink), AudioError> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or(AudioError::NoDevice)?;
    let supported = device
        .default_output_config()
        .map_err(|e| AudioError::Device(e.to_string()))?;
    let config = supported.config();
    let shared = Arc::new(Shared::new(config.sample_rate, config.channels));
    let (producer, consumer) = rtrb::RingBuffer::new(buffer_capacity(config.sample_rate));

    let stream = output_format::build(
        &device,
        config,
        supported.sample_format(),
        consumer,
        shared.clone(),
    )?;
    stream
        .play()
        .map_err(|e| AudioError::Device(e.to_string()))?;
    log::info!(
        "audio output: {} Hz, {} channels, {:?}",
        shared.sample_rate,
        shared.device_channels,
        supported.sample_format()
    );
    Ok((
        AudioOutput {
            _stream: Some(stream),
            shared: shared.clone(),
        },
        AudioSink {
            producer,
            shared,
            pushed: 0,
        },
    ))
}

/// Ring buffer size in samples for a device at `sample_rate`.
fn buffer_capacity(sample_rate: u32) -> usize {
    (sample_rate as f32 * BUFFER_SECONDS) as usize * ENGINE_CHANNELS as usize
}

/// Stands in for the device callback where there is no device (tests): the caller
/// decides when the "device" asks for audio.
pub struct ManualDevice {
    consumer: rtrb::Consumer<f32>,
    shared: Arc<Shared>,
}

impl ManualDevice {
    /// One device callback: fills `out` (interleaved stereo) exactly like a stereo
    /// device would, honouring pause, volume and clears.
    pub fn pull(&mut self, out: &mut [f32]) {
        render(out, &mut self.consumer, &self.shared);
    }

    /// Frames the next callbacks play (buffered after the latest clear).
    pub fn ready_frames(&self) -> usize {
        let consumed = self.shared.consumed.load(Ordering::Acquire);
        let discarded = self.shared.discard_until.load(Ordering::Acquire);
        let stale = discarded.saturating_sub(consumed) as usize;
        (self.consumer.slots() / ENGINE_CHANNELS as usize).saturating_sub(stale)
    }

    /// Frames the ring buffer holds when full.
    pub fn capacity_frames(&self) -> usize {
        self.consumer.buffer().capacity() / ENGINE_CHANNELS as usize
    }

    /// How many frames had been pushed when the sink was last cleared.
    pub fn cleared_at(&self) -> u64 {
        self.shared.discard_until.load(Ordering::Acquire)
    }
}

/// A stereo output driven by [`ManualDevice::pull`] instead of a sound card, with the
/// device's buffer size: playback can be tested without audio hardware.
pub fn manual_output(sample_rate: u32) -> (AudioOutput, AudioSink, ManualDevice) {
    let shared = Arc::new(Shared::new(sample_rate, ENGINE_CHANNELS));
    let (producer, consumer) = rtrb::RingBuffer::new(buffer_capacity(sample_rate));
    (
        AudioOutput {
            _stream: None,
            shared: shared.clone(),
        },
        AudioSink {
            producer,
            shared: shared.clone(),
            pushed: 0,
        },
        ManualDevice { consumer, shared },
    )
}

/// Output without a device (no sound card, tests): the clock never advances.
pub fn null_output(sample_rate: u32) -> (AudioOutput, AudioSink) {
    let shared = Arc::new(Shared::new(sample_rate, ENGINE_CHANNELS));
    let (producer, _consumer) = rtrb::RingBuffer::new(sample_rate as usize);
    (
        AudioOutput {
            _stream: None,
            shared: shared.clone(),
        },
        AudioSink {
            producer,
            shared,
            pushed: 0,
        },
    )
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut consumer: rtrb::Consumer<f32>,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream::<T, _, _>(
            config,
            move |data: &mut [T], _info| render_native(data, &mut consumer, &shared),
            |err| log::error!("audio stream error: {err}"),
            None,
        )
        .map_err(|e| AudioError::Device(e.to_string()))
}

/// Fills one device buffer from the ring buffer. Separate from the callback for tests.
pub fn render<T>(out: &mut [T], consumer: &mut rtrb::Consumer<f32>, shared: &Shared)
where
    T: Sample + FromSample<f32>,
{
    render_with(out, consumer, shared, T::from_sample);
}

/// Native conversion policy does not narrow the public generic renderer.
fn render_native<T>(out: &mut [T], consumer: &mut rtrb::Consumer<f32>, shared: &Shared)
where
    T: SizedSample + FromSample<f32>,
{
    render_with(out, consumer, shared, output_format::convert::<T>);
}

fn render_with<T>(
    out: &mut [T],
    consumer: &mut rtrb::Consumer<f32>,
    shared: &Shared,
    convert: impl Fn(f32) -> T,
) where
    T: Sample,
{
    let device_channels = shared.device_channels as usize;
    // Cleared frames are dropped even while paused, so that the mixer can fill the
    // buffer anew (after a seek or an edit) before playback starts.
    let mut consumed = shared.consumed.load(Ordering::Relaxed);
    let discard_until = shared.discard_until.load(Ordering::Acquire);
    while consumed < discard_until && consumer.slots() >= ENGINE_CHANNELS as usize {
        let _ = consumer.pop();
        let _ = consumer.pop();
        consumed += 1;
    }
    if shared.paused.load(Ordering::Acquire) {
        shared.consumed.store(consumed, Ordering::Relaxed);
        out.fill(T::EQUILIBRIUM);
        return;
    }

    let volume = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed));
    let mut played = 0u64;
    for frame in out.chunks_mut(device_channels) {
        let (l, r) = if consumed + played >= discard_until && consumer.slots() >= 2 {
            played += 1;
            (consumer.pop().unwrap_or(0.0), consumer.pop().unwrap_or(0.0))
        } else {
            (0.0, 0.0)
        };
        if device_channels == 1 {
            frame[0] = convert((l + r) * 0.5 * volume);
        } else {
            frame[0] = convert(l * volume);
            frame[1] = convert(r * volume);
            for extra in &mut frame[2..] {
                *extra = T::EQUILIBRIUM;
            }
        }
    }
    shared.consumed.store(consumed + played, Ordering::Relaxed);
    shared.played.fetch_add(played, Ordering::AcqRel);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(device_channels: u16) -> (AudioSink, rtrb::Consumer<f32>, Arc<Shared>) {
        let shared = Arc::new(Shared::new(48_000, device_channels));
        shared.paused.store(false, Ordering::Release);
        let (producer, consumer) = rtrb::RingBuffer::new(64);
        let sink = AudioSink {
            producer,
            shared: shared.clone(),
            pushed: 0,
        };
        (sink, consumer, shared)
    }

    #[test]
    fn stereo_passthrough_and_clock() {
        let (mut sink, mut consumer, shared) = setup(2);
        assert_eq!(sink.push(&[0.1, 0.2, 0.3, 0.4]), 2);
        let mut out = [0.0f32; 6];
        render(&mut out, &mut consumer, &shared);
        assert_eq!(out, [0.1, 0.2, 0.3, 0.4, 0.0, 0.0], "underrun is silence");
        assert_eq!(shared.played.load(Ordering::Acquire), 2);
    }

    #[test]
    fn surround_and_mono_devices() {
        let (mut sink, mut consumer, shared) = setup(4);
        sink.push(&[0.5, -0.5]);
        let mut out = [9.0f32; 4];
        render(&mut out, &mut consumer, &shared);
        assert_eq!(out, [0.5, -0.5, 0.0, 0.0]);

        let (mut sink, mut consumer, shared) = setup(1);
        sink.push(&[0.4, 0.2]);
        let mut out = [0.0f32; 1];
        render(&mut out, &mut consumer, &shared);
        assert!((out[0] - 0.3).abs() < 1e-6);
    }

    #[test]
    fn integer_device_format() {
        let (mut sink, mut consumer, shared) = setup(2);
        sink.push(&[1.0, -1.0]);
        let mut out = [0i16; 2];
        render(&mut out, &mut consumer, &shared);
        assert_eq!(out[0], i16::MAX);
        assert!(out[1] <= -i16::MAX);
    }

    #[test]
    fn clear_discards_buffered_frames() {
        let (mut sink, mut consumer, shared) = setup(2);
        sink.push(&[0.9, 0.9, 0.9, 0.9]);
        sink.clear();
        sink.push(&[0.1, 0.2]);
        let mut out = [0.0f32; 4];
        render(&mut out, &mut consumer, &shared);
        assert_eq!(out, [0.1, 0.2, 0.0, 0.0]);
        assert_eq!(shared.played.load(Ordering::Acquire), 1);
    }

    #[test]
    fn paused_outputs_silence_without_consuming() {
        let (mut sink, mut consumer, shared) = setup(2);
        sink.push(&[0.5, 0.5]);
        shared.paused.store(true, Ordering::Release);
        let mut out = [1.0f32; 2];
        render(&mut out, &mut consumer, &shared);
        assert_eq!(out, [0.0, 0.0]);
        assert_eq!(consumer.slots(), 2);
    }

    #[test]
    fn paused_device_drops_cleared_frames() {
        // A full buffer cleared while paused makes room for the new audio before Play.
        let (mut sink, mut consumer, shared) = setup(2);
        shared.paused.store(true, Ordering::Release);
        assert!(sink.is_paused());
        sink.push(&[0.9; 64]);
        assert_eq!((sink.free_frames(), sink.buffered_frames()), (0, 32));
        sink.clear();
        assert_eq!(sink.buffered_frames(), 0);
        let mut out = [1.0f32; 2];
        render(&mut out, &mut consumer, &shared);
        assert_eq!(out, [0.0, 0.0], "still silent");
        assert_eq!(sink.free_frames(), 32);
        sink.push(&[0.1, 0.2]);
        assert_eq!(sink.buffered_frames(), 1);
        shared.paused.store(false, Ordering::Release);
        render(&mut out, &mut consumer, &shared);
        assert_eq!(out, [0.1, 0.2]);
        assert_eq!(
            shared.played.load(Ordering::Acquire),
            1,
            "nothing else played"
        );
        assert_eq!(sink.buffered_frames(), 0);
    }

    #[test]
    fn manual_device_plays_what_was_pushed() {
        let (output, mut sink, mut device) = manual_output(48_000);
        assert_eq!(device.capacity_frames(), 24_000);
        sink.push(&[0.5, -0.5, 0.25, -0.25]);
        assert_eq!(device.ready_frames(), 2);
        let mut out = [0.0f32; 4];
        device.pull(&mut out);
        assert_eq!(out, [0.0; 4], "starts paused");
        output.set_paused(false);
        device.pull(&mut out);
        assert_eq!(out, [0.5, -0.5, 0.25, -0.25]);
        assert_eq!(output.played_frames(), 2);
        sink.push(&[0.1, 0.1]);
        sink.clear();
        assert_eq!((device.ready_frames(), device.cleared_at()), (0, 3));
    }

    #[test]
    fn push_respects_capacity() {
        let (mut sink, _consumer, _shared) = setup(2);
        let samples = vec![0.0f32; 100];
        assert_eq!(sink.push(&samples), 32);
        assert_eq!(sink.free_frames(), 0);
    }
}
