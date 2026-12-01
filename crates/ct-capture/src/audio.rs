//! Audio capture (microphone and system playback) via cpal.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};

use crate::clock::RecordingClock;

mod diagnostics;
pub(crate) use diagnostics::AudioDiagnostics;
#[cfg(any(windows, test))]
pub(crate) use diagnostics::AudioSnapshot;
mod downmix;
use downmix::{DownmixLimiter, speakers_to_stereo};
// Only Windows follows default endpoints so far; elsewhere nothing reroutes.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) mod follow;
mod format;
mod health;
pub use health::AudioHealth;
mod track_writer;
pub(crate) use track_writer::TrackWriter;

#[cfg(any(windows, test))]
mod requested_audio;
#[cfg(windows)]
pub(crate) use requested_audio::open_requested_system_audio;

/// A block of captured audio: interleaved stereo `f32` and its sample-clock end.
pub struct AudioBlock {
    pub samples: Vec<f32>,
    pub received: Instant,
}

/// A running capture stream. Keep it alive for the duration of the recording.
pub struct AudioCapture {
    _stream: Source,
    /// The recorded stream's rate: the rate the capture started with, kept when a
    /// default endpoint is followed to a device with another rate.
    pub sample_rate: u32,
    pub blocks: Receiver<AudioBlock>,
    peak: Arc<AtomicU32>,
    dropped: Arc<AtomicU64>,
    health: AudioHealth,
    #[cfg(windows)]
    diagnostics: AudioDiagnostics,
}

impl AudioCapture {
    /// Peak level since the last call, 0..=1.
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Ordering::Relaxed))
    }

    /// Samples per channel dropped rather than blocking the real-time callback.
    pub fn dropped_frames(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Retain before source close and snapshot after that close returns.
    #[cfg(windows)]
    pub(crate) fn diagnostics(&self) -> AudioDiagnostics {
        self.diagnostics.clone()
    }

    /// Shared explicit source status, independent of queued PCM and normal EOF.
    pub fn health(&self) -> AudioHealth {
        self.health.clone()
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        // Mark closing before the stream field closes/joins its native producer.
        // Do not hold the status lock during that teardown or stop its consumer.
        self.health.begin_closing();
    }
}

/// The native producer of an [`AudioCapture`]; dropping it closes and joins it.
enum Source {
    /// A named device: its stream records that device until it fails.
    Fixed(#[allow(dead_code)] cpal::Stream),
    /// The system default endpoint, followed to a new default device.
    #[cfg(windows)]
    Following(#[allow(dead_code)] follow::Follower),
}

/// What a capture records.
#[derive(Clone, Debug)]
enum Endpoint {
    /// A microphone by name, or the default input (`None`).
    Input(Option<String>),
    /// The default output's playback (WASAPI loopback).
    #[cfg(windows)]
    Loopback,
}

impl Endpoint {
    fn resolve(&self) -> Result<(cpal::Device, cpal::SupportedStreamConfig), AudioCaptureError> {
        let host = cpal::default_host();
        match self {
            Self::Input(name) => {
                let device = match name {
                    Some(name) => host
                        .input_devices()
                        .map_err(|e| AudioCaptureError::Device(e.to_string()))?
                        .find(|d| d.description().is_ok_and(|n| n.name() == name))
                        .ok_or_else(|| AudioCaptureError::NotFound(name.to_owned()))?,
                    None => host
                        .default_input_device()
                        .ok_or_else(|| AudioCaptureError::NotFound("default input".into()))?,
                };
                let config = device
                    .default_input_config()
                    .map_err(|e| AudioCaptureError::Device(e.to_string()))?;
                Ok((device, config))
            }
            #[cfg(windows)]
            Self::Loopback => {
                let device = host
                    .default_output_device()
                    .ok_or_else(|| AudioCaptureError::NotFound("default output".into()))?;
                // Building an input stream on an output device captures its playback.
                let config = device
                    .default_output_config()
                    .map_err(|e| AudioCaptureError::Device(e.to_string()))?;
                Ok((device, config))
            }
        }
    }

    /// Opened through CPAL's default-device handle, which reports a new default.
    #[cfg(windows)]
    fn follows_default(&self) -> bool {
        matches!(self, Self::Input(None) | Self::Loopback)
    }

    fn layout(&self) -> Layout {
        match self {
            Self::Input(_) => Layout::Inputs,
            #[cfg(windows)]
            Self::Loopback => Layout::Speakers,
        }
    }
}

/// How captured channels become the recorded stereo pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    /// Microphones and audio interfaces: the first two channels.
    Inputs,
    /// A playback endpoint's speaker layout: surround channels are downmixed.
    Speakers,
}

/// Per-stream conversion into the recorded track.
#[derive(Clone)]
struct StreamPlan {
    layout: Layout,
    /// The recorded track's rate; a device with another rate is converted to it.
    rate: u32,
    /// Present while the stream follows the default endpoint.
    reroute: Option<follow::Rerouter>,
}

#[derive(Clone, Debug, thiserror::Error)]
pub enum AudioCaptureError {
    #[error("audio device not found: {0}")]
    NotFound(String),
    #[error("audio device error: {0}")]
    Device(String),
    #[error("system audio capture is not implemented on this platform")]
    UnsupportedSystemAudio,
}

/// Names of the available microphones/inputs.
pub fn input_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices()
        .map(|devices| {
            devices
                .filter_map(|d| d.description().ok().map(|n| n.name().to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn default_input_device() -> Option<String> {
    cpal::default_host()
        .default_input_device()
        .and_then(|d| d.description().ok().map(|n| n.name().to_owned()))
}

/// Opens a microphone (by name, or the default input) for recording. The default
/// input is followed when Windows switches it during the recording.
pub fn open_microphone(
    name: Option<&str>,
    clock: RecordingClock,
) -> Result<AudioCapture, AudioCaptureError> {
    open(Endpoint::Input(name.map(str::to_owned)), clock)
}

/// Opens the system playback ("what you hear") through WASAPI loopback. The
/// default output is followed when Windows switches it during the recording.
#[cfg(windows)]
pub fn open_system_audio(clock: RecordingClock) -> Result<AudioCapture, AudioCaptureError> {
    open(Endpoint::Loopback, clock)
}

/// Other platforms need a native system-audio backend; an output device is not a
/// portable microphone input. Fail before accessing devices until one is available.
#[cfg(not(windows))]
pub fn open_system_audio(_clock: RecordingClock) -> Result<AudioCapture, AudioCaptureError> {
    Err(AudioCaptureError::UnsupportedSystemAudio)
}

fn open(endpoint: Endpoint, clock: RecordingClock) -> Result<AudioCapture, AudioCaptureError> {
    #[cfg(windows)]
    crate::win::ensure_mta();
    let (device, config) = endpoint.resolve()?;
    let (tx, rx) = bounded(64);
    let peak = Arc::new(AtomicU32::new(0));
    let dropped = Arc::new(AtomicU64::new(0));
    let health = AudioHealth::default();
    let sample_rate = config.sample_rate();
    let diagnostics = AudioDiagnostics::new(sample_rate, dropped.clone());
    let signals = CallbackSignals {
        peak: peak.clone(),
        dropped: dropped.clone(),
        health: health.clone(),
        diagnostics: diagnostics.clone(),
    };
    let plan = StreamPlan {
        layout: endpoint.layout(),
        rate: sample_rate,
        reroute: None,
    };
    #[cfg(windows)]
    let stream = if endpoint.follows_default() {
        let mut first = Some((device, config));
        Source::Following(follow::Follower::start(health.clone(), move |rerouter| {
            let (device, config) = match first.take() {
                Some(resolved) => resolved,
                None => endpoint.resolve()?,
            };
            let plan = StreamPlan {
                reroute: Some(rerouter),
                ..plan.clone()
            };
            format::build(
                &device,
                config,
                tx.clone(),
                signals.clone(),
                clock.clone(),
                plan,
            )
        })?)
    } else {
        Source::Fixed(start(&device, config, tx, signals, clock, plan)?)
    };
    #[cfg(not(windows))]
    let stream = Source::Fixed(start(&device, config, tx, signals, clock, plan)?);
    Ok(AudioCapture {
        _stream: stream,
        sample_rate,
        blocks: rx,
        peak,
        dropped,
        health,
        #[cfg(windows)]
        diagnostics,
    })
}

fn start(
    device: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    tx: Sender<AudioBlock>,
    signals: CallbackSignals,
    clock: RecordingClock,
    plan: StreamPlan,
) -> Result<cpal::Stream, AudioCaptureError> {
    let stream = format::build(device, config, tx, signals, clock, plan)?;
    stream
        .play()
        .map_err(|e| AudioCaptureError::Device(e.to_string()))?;
    Ok(stream)
}

#[derive(Clone)]
struct CallbackSignals {
    peak: Arc<AtomicU32>,
    dropped: Arc<AtomicU64>,
    health: AudioHealth,
    diagnostics: AudioDiagnostics,
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    tx: Sender<AudioBlock>,
    signals: CallbackSignals,
    clock: RecordingClock,
    plan: StreamPlan,
) -> Result<cpal::Stream, AudioCaptureError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let CallbackSignals {
        peak,
        dropped,
        health,
        diagnostics,
    } = signals;
    // Only a followed default device can differ from the recorded track's rate.
    // Timing then counts converted frames: queued blocks stay sample-contiguous.
    let mut resampler = (config.sample_rate != plan.rate)
        .then(|| StereoResampler::new(config.sample_rate, plan.rate));
    let rate = plan.rate;
    let mut timestamps = AudioTimestamps::with_diagnostics(diagnostics);
    let mut drift = DriftSmoother::default();
    let layout = plan.layout;
    // A surround downmix is turned down where it would exceed full scale.
    let mut limiter = (layout == Layout::Speakers && downmix::mixes(channels))
        .then(|| DownmixLimiter::new(config.sample_rate));
    let reroute = plan.reroute;
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], info| {
                let now = Instant::now();
                let mut samples = match layout {
                    Layout::Inputs => to_stereo(data, channels),
                    Layout::Speakers => speakers_to_stereo(data, channels),
                };
                if let Some(limiter) = &mut limiter {
                    limiter.apply(&mut samples);
                }
                if let Some(resampler) = &mut resampler {
                    samples = resampler.process(&samples);
                }
                let frames = samples.len() / 2;
                let received = timestamps.end(now, info.timestamp(), frames, rate);
                drift.apply(&mut samples, timestamps.take_drift_step(), rate);
                let max = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                // Bit patterns of non-negative floats order like the values themselves.
                peak.fetch_max(max.to_bits(), Ordering::Relaxed);
                // Keep the active prefix/suffix of a block crossing a pause/stop;
                // the mux trims it against the same historical clock intervals.
                let span = Duration::from_secs_f64(frames as f64 / f64::from(rate));
                if clock.has_active_range(received.checked_sub(span).unwrap_or(received), received)
                {
                    drift.remember(&samples);
                    enqueue(&tx, &dropped, AudioBlock { samples, received });
                } else {
                    drift.forget();
                }
            },
            move |err| on_stream_error(&err, &health, reroute.as_ref()),
            None,
        )
        .map_err(|e| AudioCaptureError::Device(e.to_string()))
}

/// A followed default endpoint whose stream was invalidated (the default changed,
/// or WASAPI dropped its resources) or whose device went away is reopened on the
/// current default instead of failing the recording; the follower fails the source
/// when no default can be opened. A removed endpoint reports more than one error,
/// in no fixed order (reading its capture buffer can fail before the default-change
/// notice arrives), so once a stream asked to be replaced its later errors are
/// ignored. Every other error keeps its classification by
/// [`AudioHealth::report_cpal`].
pub(crate) fn on_stream_error(
    error: &cpal::Error,
    health: &AudioHealth,
    reroute: Option<&follow::Rerouter>,
) {
    use cpal::ErrorKind;
    if let Some(reroute) = reroute {
        if reroute.pending() {
            log::debug!("audio capture error while the stream is being replaced: {error}");
            return;
        }
        if matches!(
            error.kind(),
            ErrorKind::StreamInvalidated | ErrorKind::DeviceNotAvailable
        ) && reroute.request()
        {
            log::warn!("audio capture stream lost, reopening on the default device: {error}");
            return;
        }
    }
    health.report_cpal(error);
    log::error!("audio capture error: {error}");
}

/// Preserve device sample spacing after an unusable initial callback-clock origin.
/// CPAL capture time denotes the first sample; queued blocks carry their end.
/// Contiguous packets keep exact sample spacing below their callback arrival.
/// Earlier arrivals bound a provisional origin; credible device disagreement or
/// a large arrival lag re-synchronizes the stream.
#[cfg_attr(test, derive(Default))]
struct AudioTimestamps {
    anchor: Option<AudioTimeAnchor>,
    chain: Option<SampleChain>,
    diagnostics: AudioDiagnostics,
    /// Set by [`AudioTimestamps::end`] when that packet re-synchronized a credible
    /// device clock that drifted past tolerance: by how many whole frames the
    /// packet moved against the sample chain, positive when later (a gap).
    drift_step: Option<i64>,
}

/// Without credible device time, packets may lag their callback arrival this far
/// before the stream re-synchronizes. Delivery jitter must not become silence.
const ARRIVAL_TOLERANCE: Duration = Duration::from_millis(40);
/// Upper bound on tolerated credible device/sample-count disagreement. Short
/// packets use half the smaller adjacent span, distinguishing losses at that
/// observed packet size. Smaller unobserved losses can still fall below tolerance.
const DEVICE_TOLERANCE: Duration = Duration::from_millis(5);

/// Sample-counted ends since the packet that (re)started the chain.
struct SampleChain {
    origin: Instant,
    frames: u64,
    last_span: Duration,
}

impl SampleChain {
    fn end_after(&self, frames: usize, rate: u32) -> Option<Instant> {
        let total = u128::from(self.frames + frames as u64);
        let nanos = u64::try_from(total * 1_000_000_000 / u128::from(rate)).ok()?;
        self.origin.checked_add(Duration::from_nanos(nanos))
    }
}

struct AudioTimeAnchor {
    source: cpal::StreamInstant,
    wall: Instant,
    recovered: bool,
}

impl AudioTimeAnchor {
    /// Treats `end` as the end of the packet whose first sample the device stamped
    /// `capture`. A later packet with an earlier capture time may replace it.
    fn provisional(capture: cpal::StreamInstant, end: Instant, span: Duration) -> Self {
        Self {
            source: capture,
            wall: end.checked_sub(span).unwrap_or(end),
            recovered: true,
        }
    }

    fn end(&self, capture: cpal::StreamInstant, span: Duration) -> Option<Instant> {
        let first = if let Some(delta) = capture.checked_duration_since(self.source) {
            self.wall.checked_add(delta)
        } else {
            self.wall.checked_sub(self.source.duration_since(capture))
        }?;
        first.checked_add(span)
    }
}

impl AudioTimestamps {
    fn with_diagnostics(diagnostics: AudioDiagnostics) -> Self {
        Self {
            anchor: None,
            chain: None,
            diagnostics,
            drift_step: None,
        }
    }

    /// The drift step of the packet just timed, if it made one.
    fn take_drift_step(&mut self) -> Option<i64> {
        self.drift_step.take()
    }

    /// For a packet that ends the sample chain: where a re-synchronization caused by
    /// clock drift places it, and records that step. Drift crosses the tolerance (or,
    /// for a fast device, the callback arrival) by a sliver; a lost packet spans at
    /// least twice the tolerance and keeps its device-time silence. Provisional
    /// origins are not drift. The step is truncated to whole frames: the chain keeps
    /// its sample grid and never moves further than the measured drift.
    fn drift_end(
        &mut self,
        now: Instant,
        credible: Option<Instant>,
        frames: usize,
        rate: u32,
        span: Duration,
    ) -> Option<Instant> {
        self.drift_step = None;
        let ordinary = self.anchor.as_ref().is_some_and(|anchor| !anchor.recovered);
        let chain = self.chain.as_ref().filter(|_| ordinary)?;
        let (end, expected) = (credible?, chain.end_after(frames, rate)?);
        let tolerance = DEVICE_TOLERANCE.min(span.min(chain.last_span) / 2);
        let ahead = end.saturating_duration_since(expected);
        let behind = expected.saturating_duration_since(end);
        let disagreement = ahead.max(behind);
        if disagreement > tolerance * 3 / 2 {
            return None;
        }
        let moved = (disagreement.as_nanos() * u128::from(rate) / 1_000_000_000) as u64;
        let shift =
            Duration::from_nanos((u128::from(moved) * 1_000_000_000 / u128::from(rate)) as u64);
        let placed = if ahead > behind {
            expected.checked_add(shift)
        } else {
            expected.checked_sub(shift)
        }
        .filter(|placed| *placed <= now && moved > 0)?;
        let moved = moved as i64;
        self.drift_step = Some(if ahead > behind { moved } else { -moved });
        Some(placed)
    }

    fn end(
        &mut self,
        now: Instant,
        timestamp: cpal::InputStreamTimestamp,
        frames: usize,
        rate: u32,
    ) -> Instant {
        // Count every callback before active-range filtering. Frames are native ones
        // unless a followed default device is converted to the recorded rate.
        self.diagnostics.callback(frames);
        let span = Duration::from_secs_f64(frames as f64 / f64::from(rate));
        let needs_anchor = self.anchor.as_ref().is_none_or(|anchor| {
            // A one-off bad first capture timestamp can return to the normal
            // clock. Do not let that provisional origin discard later buffers.
            anchor.recovered
                && timestamp
                    .capture
                    .checked_duration_since(anchor.source)
                    .is_none()
        });
        if needs_anchor {
            let ordinary = AudioTimeAnchor {
                source: timestamp.callback,
                wall: now,
                recovered: false,
            };
            self.anchor = Some(
                if ordinary
                    .end(timestamp.capture, span)
                    .is_none_or(|end| end > now)
                {
                    // Use receipt as the provisional end; device latency is unknown.
                    // Subsequent capture deltas retain spacing despite delivery jitter.
                    self.diagnostics.provisional_origin();
                    AudioTimeAnchor::provisional(timestamp.capture, now, span)
                } else {
                    ordinary
                },
            );
        }
        let device = self
            .anchor
            .as_ref()
            .and_then(|anchor| anchor.end(timestamp.capture, span));
        let credible = device.filter(|&end| end <= now);
        // Later faults must never reintroduce future gaps or runaway padding.
        let observed = device.unwrap_or(now).min(now);
        if let Some(chain) = &mut self.chain
            && let Some(expected) = chain.end_after(frames, rate)
            && expected <= now
            && match credible {
                Some(end) => {
                    end.saturating_duration_since(expected)
                        .max(expected.saturating_duration_since(end))
                        <= DEVICE_TOLERANCE.min(span.min(chain.last_span) / 2)
                }
                None => now.saturating_duration_since(expected) <= ARRIVAL_TOLERANCE,
            }
        {
            chain.frames += frames as u64;
            chain.last_span = span;
            self.drift_step = None;
            return expected;
        }
        let drift_end = self.drift_end(now, credible, frames, rate, span);
        if credible.is_none() {
            // Continue device spacing from this re-synchronized packet.
            self.diagnostics.provisional_origin();
            self.anchor = Some(AudioTimeAnchor::provisional(
                timestamp.capture,
                observed,
                span,
            ));
        }
        if self.chain.is_some() {
            self.diagnostics.chain_restarted();
        } else {
            self.diagnostics.chain_started();
        }
        let origin = drift_end.unwrap_or(observed);
        self.chain = Some(SampleChain {
            origin,
            frames: 0,
            last_span: span,
        });
        origin
    }
}

/// Smooths the step a clock-drift re-synchronization makes between two queued
/// blocks; where the block is placed stays unchanged. A block placed later gets a
/// short ramp from the previous block's last frame across the gap instead of
/// silence; one placed earlier eases its offset against that frame out over 2 ms
/// instead of jumping. Lost packets and provisional origins are never touched.
#[derive(Default)]
struct DriftSmoother {
    /// The last frame of the previous queued block.
    last: Option<[f32; 2]>,
}

impl DriftSmoother {
    /// `step` comes from [`AudioTimestamps::take_drift_step`] (whole frames); `rate`
    /// is the rate of `samples`, interleaved stereo.
    fn apply(&self, samples: &mut Vec<f32>, step: Option<i64>, rate: u32) {
        let (Some(moved), Some(last)) = (step, self.last) else {
            return;
        };
        let frames = samples.len() / 2;
        if frames == 0 || moved == 0 {
            return;
        }
        if moved > 0 {
            // Exactly the frames the mux would fill with silence before this block.
            let gap = moved as usize;
            let first = [samples[0], samples[1]];
            let bridge: Vec<f32> = (1..=gap)
                .flat_map(|frame| {
                    let weight = frame as f32 / (gap + 1) as f32;
                    [
                        last[0] + (first[0] - last[0]) * weight,
                        last[1] + (first[1] - last[1]) * weight,
                    ]
                })
                .collect();
            samples.splice(0..0, bridge);
        } else {
            // The mux skips the frames that repeat time already written.
            let overlap = moved.unsigned_abs() as usize;
            if overlap >= frames {
                return;
            }
            // This block's frame at the previous block's last instant.
            let joint = [samples[overlap * 2 - 2], samples[overlap * 2 - 1]];
            let offset = [last[0] - joint[0], last[1] - joint[1]];
            let ramp = (rate as usize / 500).clamp(1, frames - overlap);
            for frame in 0..ramp {
                let weight = 1.0 - frame as f32 / ramp as f32;
                samples[(overlap + frame) * 2] += offset[0] * weight;
                samples[(overlap + frame) * 2 + 1] += offset[1] * weight;
            }
        }
    }

    fn remember(&mut self, samples: &[f32]) {
        self.last = samples.as_chunks::<2>().0.last().copied();
    }

    /// A block that was not queued breaks the continuity this relies on.
    fn forget(&mut self) {
        self.last = None;
    }
}

fn enqueue(sender: &Sender<AudioBlock>, dropped: &AtomicU64, block: AudioBlock) {
    if let Err(TrySendError::Full(block)) = sender.try_send(block) {
        dropped.fetch_add((block.samples.len() / 2) as u64, Ordering::Relaxed);
    }
}

/// Opens a microphone only to watch its level ([`AudioCapture::take_peak`]), e.g. for a
/// meter before recording. Nothing is queued in [`AudioCapture::blocks`].
pub fn monitor_microphone(name: Option<&str>) -> Result<AudioCapture, AudioCaptureError> {
    // Blocks are not sent while the clock is paused; peaks are measured anyway.
    let clock = RecordingClock::start();
    clock.pause();
    open_microphone(name, clock)
}

/// Converts interleaved samples with any channel count to interleaved stereo.
pub fn to_stereo<T>(data: &[T], channels: usize) -> Vec<f32>
where
    T: Copy,
    f32: FromSample<T>,
{
    let channels = channels.max(1);
    let mut out = Vec::with_capacity(data.len() / channels * 2);
    for frame in data.chunks_exact(channels) {
        let l = f32::from_sample_(frame[0]);
        let r = if channels > 1 {
            f32::from_sample_(frame[1])
        } else {
            l
        };
        out.push(l);
        out.push(r);
    }
    out
}

/// Linear interpolation of interleaved stereo between two rates, continuous
/// across blocks. Only a followed default device whose rate differs from the
/// recorded track needs it; it is not meant as a high-quality converter.
struct StereoResampler {
    /// Input frames per output frame.
    step: f64,
    /// Next output position in input frames of the current block; -1 addresses
    /// the last frame of the previous block.
    position: f64,
    previous: [f32; 2],
}

impl StereoResampler {
    fn new(input_rate: u32, output_rate: u32) -> Self {
        Self {
            step: f64::from(input_rate) / f64::from(output_rate.max(1)),
            position: 0.0,
            previous: [0.0; 2],
        }
    }

    fn process(&mut self, input: &[f32]) -> Vec<f32> {
        let frames = input.len() / 2;
        if frames == 0 {
            return Vec::new();
        }
        let previous = self.previous;
        let frame = |index: isize| -> [f32; 2] {
            if index < 0 {
                previous
            } else {
                let i = index as usize * 2;
                [input[i], input[i + 1]]
            }
        };
        let last = (frames - 1) as f64;
        let mut out = Vec::with_capacity((frames as f64 / self.step) as usize * 2 + 4);
        let mut position = self.position;
        while position <= last {
            let index = position.floor();
            let fraction = (position - index) as f32;
            let a = frame(index as isize);
            let b = if fraction > 0.0 {
                frame(index as isize + 1)
            } else {
                a
            };
            out.push(a[0] + (b[0] - a[0]) * fraction);
            out.push(a[1] + (b[1] - a[1]) * fraction);
            position += self.step;
        }
        self.position = position - frames as f64;
        self.previous = frame(frames as isize - 1);
        out
    }
}

#[cfg(test)]
#[path = "audio/future_tests.rs"]
mod future_tests;

#[cfg(test)]
#[path = "audio/continuity_tests.rs"]
mod continuity_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_timestamps_never_schedule_samples_beyond_callback_arrival() {
        let now = Instant::now();
        let stamp = |callback, capture| cpal::InputStreamTimestamp {
            callback: cpal::StreamInstant::from_millis(callback),
            capture: cpal::StreamInstant::from_millis(capture),
        };
        let mut first = AudioTimestamps::default();
        assert_eq!(first.end(now, stamp(100, 3_600_100), 960, 48_000), now);

        let mut running = AudioTimestamps::default();
        assert_eq!(running.end(now, stamp(100, 80), 960, 48_000), now);
        let later = now + Duration::from_millis(20);
        assert_eq!(
            running.end(later, stamp(120, 3_600_120), 960, 48_000),
            later
        );
        // A transient device-clock jump must not corrupt the established anchor.
        assert_eq!(
            running.end(
                now + Duration::from_millis(80),
                stamp(180, 120),
                960,
                48_000
            ),
            now + Duration::from_millis(40)
        );
    }

    #[test]
    fn delayed_audio_callbacks_keep_device_sample_time_and_queues_are_bounded() {
        let now = Instant::now();
        let mut timestamps = AudioTimestamps::default();
        let stamp = |callback, capture| cpal::InputStreamTimestamp {
            callback: cpal::StreamInstant::from_millis(callback),
            capture: cpal::StreamInstant::from_millis(capture),
        };
        assert_eq!(timestamps.end(now, stamp(100, 80), 960, 48_000), now);
        assert_eq!(
            timestamps.end(
                now + Duration::from_millis(120),
                stamp(220, 100),
                960,
                48_000
            ),
            now + Duration::from_millis(20)
        );
        let (tx, rx) = bounded(1);
        let dropped = AtomicU64::new(0);
        enqueue(
            &tx,
            &dropped,
            AudioBlock {
                samples: vec![0.25; 8],
                received: now,
            },
        );
        enqueue(
            &tx,
            &dropped,
            AudioBlock {
                samples: vec![0.5; 12],
                received: now,
            },
        );
        assert_eq!(rx.len(), 1);
        assert_eq!(dropped.load(Ordering::Relaxed), 6);
        assert_eq!(rx.recv().unwrap().samples, vec![0.25; 8]);
    }

    #[cfg(not(windows))]
    #[test]
    fn system_audio_is_explicitly_unavailable_without_a_native_backend() {
        assert!(matches!(
            open_system_audio(RecordingClock::start()),
            Err(AudioCaptureError::UnsupportedSystemAudio)
        ));
    }

    #[test]
    fn channel_conversion() {
        assert_eq!(to_stereo(&[0.5f32, -0.5], 1), vec![0.5, 0.5, -0.5, -0.5]);
        assert_eq!(
            to_stereo(&[0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6], 3),
            vec![0.1, 0.2, 0.4, 0.5]
        );
        let ints = to_stereo(&[i16::MAX, i16::MIN], 2);
        assert!((ints[0] - 1.0).abs() < 1e-3 && (ints[1] + 1.0).abs() < 1e-3);
    }

    fn close(actual: &[f32], expected: &[f32]) -> bool {
        actual.len() == expected.len()
            && actual
                .iter()
                .zip(expected)
                .all(|(a, e)| (a - e).abs() < 1e-6)
    }

    #[test]
    fn surround_loopback_keeps_centre_and_surround_channels() {
        let side = std::f32::consts::FRAC_1_SQRT_2;
        // 5.1: FL FR FC LFE SL SR. Dialogue lives in the centre channel.
        let centre = speakers_to_stereo(&[0.0f32, 0.0, 0.5, 0.0, 0.0, 0.0], 6);
        assert!(close(&centre, &[0.5 * side, 0.5 * side]), "{centre:?}");
        assert!(close(
            &speakers_to_stereo(&[0.5f32, 0.0, 0.0, 0.0, 0.0, 0.0], 6),
            &[0.5, 0.0]
        ));
        assert!(close(
            &speakers_to_stereo(&[0.0f32, 0.0, 0.0, 0.0, 0.0, 0.4], 6),
            &[0.0, 0.4 * side]
        ));
        // The LFE is left out, as in an ordinary stereo downmix.
        assert!(close(
            &speakers_to_stereo(&[0.0f32, 0.0, 0.0, 0.9, 0.0, 0.0], 6),
            &[0.0, 0.0]
        ));
        // 7.1: FL FR FC LFE BL BR SL SR.
        let rear = speakers_to_stereo(&[0.0f32, 0.0, 0.0, 0.0, 0.2, 0.0, 0.0, 0.4], 8);
        assert!(close(&rear, &[0.2 * side, 0.4 * side]), "{rear:?}");
        let centre = speakers_to_stereo(&[0.0f32, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0], 8);
        assert!(close(&centre, &[0.5 * side, 0.5 * side]));
        // Quad: FL FR BL BR.
        assert!(close(
            &speakers_to_stereo(&[0.1f32, 0.2, 0.3, 0.4], 4),
            &[0.1 + 0.3 * side, 0.2 + 0.4 * side]
        ));
        // Stereo content on a surround endpoint keeps its level. The sum is not
        // clipped here: the stream's DownmixLimiter turns overloads down.
        assert!(close(
            &speakers_to_stereo(&[0.8f32, -0.6, 0.0, 0.0, 0.0, 0.0], 6),
            &[0.8, -0.6]
        ));
        assert!(close(
            &speakers_to_stereo(&[1.0f32, -1.0, 1.0, 0.0, 1.0, -1.0], 6),
            &[1.0 + 2.0 * side, -1.0]
        ));
        // Two frames stay frames; other channel counts convert like inputs.
        assert_eq!(speakers_to_stereo(&[0.1f32; 12], 6).len(), 4);
        assert_eq!(
            speakers_to_stereo(&[0.5f32, -0.5], 1),
            to_stereo(&[0.5f32, -0.5], 1)
        );
        assert_eq!(
            speakers_to_stereo(&[0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6], 3),
            to_stereo(&[0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6], 3)
        );
    }

    #[test]
    fn a_followed_device_at_another_rate_is_converted_continuously() {
        let sine = |rate: u32, frames: usize| -> Vec<f32> {
            (0..frames)
                .flat_map(|i| {
                    let v = (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.5;
                    [v, -v]
                })
                .collect()
        };
        for (from, to) in [(44_100, 48_000), (48_000, 44_100), (192_000, 48_000)] {
            let input = sine(from, from as usize);
            let mut whole = StereoResampler::new(from, to);
            let expected = whole.process(&input);
            // Odd callback sizes give the same samples as one large block.
            let mut blocks = StereoResampler::new(from, to);
            let mut output = Vec::new();
            for block in input.chunks(2 * 441) {
                output.extend(blocks.process(block));
            }
            assert!(output.len().abs_diff(expected.len()) <= 2, "{from} -> {to}");
            let seams = output
                .iter()
                .zip(&expected)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            assert!(
                seams < 1e-4,
                "{from} -> {to}: block seams differ by {seams}"
            );
            let frames = output.len() / 2;
            assert!(
                frames.abs_diff(to as usize) <= 1,
                "{from} -> {to}: {frames}"
            );
            // Still the same tone at the recorded track's rate.
            let reference = sine(to, frames);
            let error = output
                .iter()
                .zip(&reference)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            assert!(error < 0.01, "{from} -> {to}: {error}");
        }
    }

    #[test]
    fn an_invalidated_default_stream_is_reopened_instead_of_failing() {
        let health = AudioHealth::default();
        let reopened = Arc::new(AtomicU64::new(0));
        struct Stream;
        impl follow::Capture for Stream {
            fn play(&self) -> Result<(), AudioCaptureError> {
                Ok(())
            }
        }
        let rerouters = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (count, kept) = (reopened.clone(), rerouters.clone());
        let follower = follow::Follower::start(health.clone(), move |rerouter| {
            count.fetch_add(1, Ordering::SeqCst);
            kept.lock().unwrap().push(rerouter);
            Ok(Stream)
        })
        .unwrap();
        let first = rerouters.lock().unwrap()[0].clone();
        let invalidated = cpal::Error::new(cpal::ErrorKind::StreamInvalidated);
        on_stream_error(&invalidated, &health, Some(&first));
        let deadline = Instant::now() + Duration::from_secs(5);
        while reopened.load(Ordering::SeqCst) < 2 {
            assert!(
                Instant::now() < deadline,
                "the default switch was not followed"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            health.failure().is_none(),
            "a default switch failed the source"
        );
        // A named device (no rerouter) keeps failing on an invalidated stream.
        let named = AudioHealth::default();
        on_stream_error(&invalidated, &named, None);
        assert!(named.failure().is_some());
        // A followed endpoint that went away is reopened on the current default
        // too; the follower fails the source only when none can be opened.
        let second = rerouters.lock().unwrap()[1].clone();
        on_stream_error(
            &cpal::Error::new(cpal::ErrorKind::DeviceNotAvailable),
            &health,
            Some(&second),
        );
        while reopened.load(Ordering::SeqCst) < 3 {
            assert!(
                Instant::now() < deadline,
                "the lost device was not followed"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(health.failure().is_none());
        // Errors other than a lost stream keep their classification.
        let third = rerouters.lock().unwrap()[2].clone();
        let backend = AudioHealth::default();
        on_stream_error(
            &cpal::Error::new(cpal::ErrorKind::BackendError),
            &backend,
            Some(&third),
        );
        assert!(backend.failure().is_some());
        drop(follower);
        // Once nothing follows, an invalidation is a failure again.
        let closed = AudioHealth::default();
        on_stream_error(&invalidated, &closed, Some(&third));
        assert!(closed.failure().is_some());
    }

    /// Counts the streams a follower builds; `open` fails from build `fail_from` on
    /// as it does when no default device exists any more.
    fn counted_follower(
        health: &AudioHealth,
        fail_from: u64,
    ) -> (
        follow::Follower,
        Arc<AtomicU64>,
        Arc<std::sync::Mutex<Vec<follow::Rerouter>>>,
    ) {
        struct Stream;
        impl follow::Capture for Stream {
            fn play(&self) -> Result<(), AudioCaptureError> {
                Ok(())
            }
        }
        let built = Arc::new(AtomicU64::new(0));
        let rerouters = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (count, kept) = (built.clone(), rerouters.clone());
        let follower = follow::Follower::start(health.clone(), move |rerouter| {
            if count.load(Ordering::SeqCst) >= fail_from {
                return Err(AudioCaptureError::NotFound("default output".into()));
            }
            count.fetch_add(1, Ordering::SeqCst);
            kept.lock().unwrap().push(rerouter);
            Ok(Stream)
        })
        .unwrap();
        (follower, built, rerouters)
    }

    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn every_error_of_a_removed_default_endpoint_is_followed_not_failed() {
        use cpal::ErrorKind;
        // A removed USB or Bluetooth default reports both, in either order: the
        // capture buffer read fails (DeviceNotAvailable) and the default changes
        // (StreamInvalidated). Later errors of that dying stream follow as well.
        for errors in [
            [
                ErrorKind::StreamInvalidated,
                ErrorKind::DeviceNotAvailable,
                ErrorKind::BackendError,
            ],
            [
                ErrorKind::DeviceNotAvailable,
                ErrorKind::StreamInvalidated,
                ErrorKind::DeviceNotAvailable,
            ],
        ] {
            let health = AudioHealth::default();
            let (follower, built, rerouters) = counted_follower(&health, u64::MAX);
            let first = rerouters.lock().unwrap()[0].clone();
            for kind in errors {
                on_stream_error(&cpal::Error::new(kind), &health, Some(&first));
                assert!(
                    health.failure().is_none(),
                    "{errors:?}: {kind:?} from the replaced stream failed the source"
                );
            }
            wait_until("the removed default was not followed", || {
                built.load(Ordering::SeqCst) == 2
            });
            // The replacement records on; its own loss is followed again.
            let second = rerouters.lock().unwrap()[1].clone();
            on_stream_error(
                &cpal::Error::new(ErrorKind::DeviceNotAvailable),
                &health,
                Some(&second),
            );
            wait_until("the replacement's loss was not followed", || {
                built.load(Ordering::SeqCst) == 3
            });
            assert!(health.failure().is_none());
            drop(follower);
            assert_eq!(built.load(Ordering::SeqCst), 3, "{errors:?}");
        }
    }

    #[test]
    fn a_lost_default_endpoint_without_any_default_left_fails_the_source() {
        let health = AudioHealth::default();
        let (follower, _, rerouters) = counted_follower(&health, 1);
        let first = rerouters.lock().unwrap()[0].clone();
        on_stream_error(
            &cpal::Error::new(cpal::ErrorKind::DeviceNotAvailable),
            &health,
            Some(&first),
        );
        wait_until("a missing default stayed silent", || {
            health.failure().is_some()
        });
        assert!(matches!(
            health.failure(),
            Some(AudioCaptureError::NotFound(name)) if name == "default output"
        ));
        drop(follower);
    }
}

#[cfg(test)]
#[path = "audio/continuity_extra_tests.rs"]
mod continuity_extra_tests;

#[cfg(test)]
#[path = "audio/continuity_drift_tests.rs"]
mod continuity_drift_tests;

#[cfg(test)]
#[path = "audio/drift_smoothing_tests.rs"]
mod drift_smoothing_tests;

#[cfg(test)]
#[path = "audio/diagnostics_tests.rs"]
mod diagnostics_tests;
