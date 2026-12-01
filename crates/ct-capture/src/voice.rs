//! Voice recording: one microphone into an audio file of its own (narration recorded
//! onto the timeline while it plays).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError};
use ct_media::{AudioSettings, AudioStream, MediaError, MediaWriter};
use ct_model::Time;
use ct_model::media::stream_title;

use crate::audio::{
    AudioBlock, AudioCapture, AudioCaptureError, AudioHealth, TrackWriter, open_microphone,
};
use crate::clock::RecordingClock;

/// How often the encoder thread looks for the stop request while no audio arrives.
const POLL: Duration = Duration::from_millis(20);

#[derive(Debug, thiserror::Error)]
pub enum VoiceError {
    #[error(transparent)]
    Audio(#[from] AudioCaptureError),
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("no sound was recorded")]
    NoAudio,
    #[error("the voice encoder stopped")]
    Encoder,
    /// A finalized, playable take whose source failed before normal completion.
    #[error("{error}")]
    Interrupted {
        recording: VoiceRecording,
        error: AudioCaptureError,
    },
}

/// A finished voice recording.
#[derive(Debug, Clone, PartialEq)]
pub struct VoiceRecording {
    pub path: PathBuf,
    /// Length of the audio written.
    pub duration: Time,
}

/// Records one audio source (a microphone) into a Matroska audio file with lossless
/// FLAC, which stays readable up to the last block written if the program ends early.
pub struct VoiceRecorder {
    capture: Option<AudioCapture>,
    clock: RecordingClock,
    stop: Arc<AtomicBool>,
    encoder: Option<JoinHandle<Result<i64, VoiceError>>>,
    output: PathBuf,
    sample_rate: u32,
    health: AudioHealth,
}

impl VoiceRecorder {
    /// Opens microphone `name` (`None`: the default one) and the file `output`, which
    /// is replaced if it exists. Recording starts with [`VoiceRecorder::begin`]: the
    /// file begins at that moment, so the time it takes to open the device and the
    /// encoder is not in front of the voice.
    pub fn open(microphone: Option<&str>, output: PathBuf) -> Result<Self, VoiceError> {
        // The microphone sends nothing until the clock runs.
        let clock = RecordingClock::start();
        clock.pause();
        let capture = open_microphone(microphone, clock.clone())?;
        let mut recorder = Self::from_blocks_with_health(
            capture.blocks.clone(),
            capture.sample_rate,
            clock,
            output,
            capture.health(),
        )?;
        recorder.capture = Some(capture);
        Ok(recorder)
    }

    /// Starts the recording of a recorder whose clock waits (see
    /// [`VoiceRecorder::open`]): file time 0 is now. Does nothing on a running clock.
    pub fn begin(&self) {
        self.clock.resume();
    }

    /// Records the stereo blocks of any audio source (a microphone, or synthetic sound
    /// in tests) at `sample_rate`. `clock` maps every block's sample-clock end to
    /// active recording intervals, retaining gaps and removing overlaps/paused samples.
    pub fn from_blocks(
        blocks: Receiver<AudioBlock>,
        sample_rate: u32,
        clock: RecordingClock,
        output: PathBuf,
    ) -> Result<Self, VoiceError> {
        Self::from_blocks_with_health(blocks, sample_rate, clock, output, AudioHealth::default())
    }

    /// Records blocks with an explicit source-status handle. Normal channel EOF
    /// remains a valid finite source; health reporting does not stop the encoder.
    pub fn from_blocks_with_health(
        blocks: Receiver<AudioBlock>,
        sample_rate: u32,
        clock: RecordingClock,
        output: PathBuf,
        health: AudioHealth,
    ) -> Result<Self, VoiceError> {
        if let Some(dir) = output.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let stop = Arc::new(AtomicBool::new(false));
        // FFmpeg contexts stay on the encoder thread; it reports whether it could start.
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let encoder = {
            let (clock, stop, output) = (clock.clone(), stop.clone(), output.clone());
            std::thread::Builder::new()
                .name("voice-encoder".into())
                .spawn(move || {
                    let stream = AudioStream {
                        settings: AudioSettings {
                            encoder: "flac".into(),
                            sample_rate,
                            channels: 2,
                            bitrate: None,
                        },
                        title: Some(stream_title::NARRATION.into()),
                    };
                    let mut writer = match MediaWriter::create_multi(&output, &[], &[stream], &[]) {
                        Ok(writer) => {
                            let _ = ready_tx.send(Ok(()));
                            writer
                        }
                        Err(err) => {
                            let _ = ready_tx.send(Err(err));
                            return Err(VoiceError::Encoder);
                        }
                    };
                    let mut track = TrackWriter::default();
                    let written =
                        encode(&mut writer, &mut track, &blocks, sample_rate, &clock, &stop);
                    // Also after an error, so the audio written until then stays usable.
                    let finished = writer.finish();
                    written?;
                    finished?;
                    Ok(track.frames())
                })?
        };
        match ready_rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                let _ = encoder.join();
                return Err(err.into());
            }
            Err(_) => return Err(VoiceError::Encoder),
        }
        Ok(Self {
            capture: None,
            clock,
            stop,
            encoder: Some(encoder),
            output,
            sample_rate,
            health,
        })
    }

    /// The file being written.
    pub fn output(&self) -> &Path {
        &self.output
    }

    /// The source's shared explicit status; inspecting it does not stop recording.
    pub fn source_health(&self) -> AudioHealth {
        self.health.clone()
    }

    /// Time since the start.
    pub fn elapsed(&self) -> Time {
        self.clock.now()
    }

    /// Peak level since the last call, 0..=1 (0 without a microphone).
    pub fn level(&self) -> f32 {
        self.capture.as_ref().map_or(0.0, AudioCapture::take_peak)
    }

    /// Whether the source failed or the encoder stopped by itself. The owner must
    /// call [`VoiceRecorder::stop`] to close the producer and finalize queued sound.
    pub fn has_failed(&self) -> bool {
        self.health.failure().is_some()
            || self.encoder.as_ref().is_some_and(JoinHandle::is_finished)
    }

    fn shutdown(&mut self) -> Result<i64, VoiceError> {
        self.shutdown_with(drop)
    }

    /// The close operation must return only after its source is quiescent. Keeping
    /// this boundary explicit also permits testing final callbacks without devices.
    fn shutdown_with(
        &mut self,
        close: impl FnOnce(Option<AudioCapture>),
    ) -> Result<i64, VoiceError> {
        self.health.begin_closing();
        // Closing the microphone first lets the encoder write its last block.
        close(self.capture.take());
        self.stop.store(true, Ordering::Relaxed);
        match self.encoder.take().map(JoinHandle::join) {
            Some(Ok(result)) => result,
            Some(Err(_)) => Err(VoiceError::Encoder),
            None => Ok(0),
        }
    }

    /// Finishes the file. A recording without any sound is removed.
    pub fn stop(mut self) -> Result<VoiceRecording, VoiceError> {
        let frames = self.shutdown()?;
        let failure = self.health.failure();
        if frames == 0 {
            let _ = std::fs::remove_file(&self.output);
            return Err(failure.map_or(VoiceError::NoAudio, VoiceError::Audio));
        }
        let recording = VoiceRecording {
            path: self.output.clone(),
            duration: Time::from_samples(frames, self.sample_rate),
        };
        match failure {
            Some(error) => Err(VoiceError::Interrupted { recording, error }),
            None => Ok(recording),
        }
    }

    /// Stops and removes the file.
    pub fn discard(mut self) {
        let _ = self.shutdown();
        let _ = std::fs::remove_file(&self.output);
    }
}

impl Drop for VoiceRecorder {
    fn drop(&mut self) {
        if self.encoder.is_some() {
            let _ = self.shutdown();
        }
    }
}

#[cfg(test)]
#[path = "voice/shutdown_tests.rs"]
mod shutdown_tests;

/// Writes blocks until `stop` is set (then the blocks still queued) or the source
/// disconnects.
fn encode(
    writer: &mut MediaWriter,
    track: &mut TrackWriter,
    blocks: &Receiver<AudioBlock>,
    sample_rate: u32,
    clock: &RecordingClock,
    stop: &AtomicBool,
) -> Result<(), VoiceError> {
    loop {
        let stopping = stop.load(Ordering::Relaxed);
        for block in blocks.try_iter() {
            track.write(writer, 0, sample_rate, clock, &block)?;
        }
        if stopping {
            return Ok(());
        }
        match blocks.recv_timeout(POLL) {
            Ok(block) => track.write(writer, 0, sample_rate, clock, &block)?,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::unbounded;
    use std::time::Instant;

    fn out(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("ct-voice-{}", std::process::id()))
            .join(name)
    }

    /// `seconds` of a 440 Hz tone in blocks of 10 ms, as a microphone delivers them from
    /// `start` on: each block arrives when its last sample has been taken (however
    /// long the test takes to send them).
    fn tone(seconds: f64, rate: u32, start: Instant) -> Vec<AudioBlock> {
        let block = rate as usize / 100;
        let total = (seconds * rate as f64) as usize;
        (0..total / block)
            .map(|b| AudioBlock {
                samples: (b * block..(b + 1) * block)
                    .flat_map(|i| {
                        let v = (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
                        [v * 0.5, v * 0.5]
                    })
                    .collect(),
                received: start + Duration::from_millis(10 * (b as u64 + 1)),
            })
            .collect()
    }

    #[test]
    fn synthetic_sound_becomes_a_decodable_file() {
        let path = out("narration.mka");
        let (tx, rx) = unbounded();
        // The microphone runs with the clock, also while the encoder opens.
        let started = Instant::now();
        let recorder =
            VoiceRecorder::from_blocks(rx, 48_000, RecordingClock::start(), path.clone()).unwrap();
        for block in tone(1.5, 48_000, started) {
            tx.send(block).unwrap();
        }
        let recording = recorder.stop().unwrap();
        assert_eq!(recording.path, path);
        assert!(
            (recording.duration.as_seconds() - 1.5).abs() < 0.05,
            "{:?}",
            recording.duration
        );
        let info = ct_media::probe(&path).unwrap();
        assert_eq!(info.audio.len(), 1);
        assert_eq!(info.audio[0].codec, "flac");
        assert_eq!(
            info.audio[0].title.as_deref(),
            Some(stream_title::NARRATION)
        );
        assert!(
            (info.duration.as_seconds() - 1.5).abs() < 0.05,
            "{:?}",
            info.duration
        );
        let _ = std::fs::remove_file(path);
    }

    /// Where the first sample louder than `level` sits in a decoded file, in seconds.
    fn first_loud(path: &Path, level: f32) -> f64 {
        let mut decoder = ct_media::AudioDecoder::open(path, None, 48_000, 2).unwrap();
        let mut frames = 0;
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            if let Some(i) = chunk.samples.iter().position(|s| s.abs() > level) {
                return (frames + i / 2) as f64 / 48_000.0;
            }
            frames += chunk.samples.len() / 2;
        }
        panic!("nothing louder than {level}");
    }

    #[test]
    fn the_file_starts_when_the_recording_begins() {
        let path = out("lead.mka");
        let (tx, rx) = unbounded();
        // As `open` sets it up: nothing counts until `begin` (but the moment before the
        // pause).
        let starting = Instant::now();
        let clock = RecordingClock::start();
        clock.pause();
        let before_pause = starting.elapsed();
        let recorder = VoiceRecorder::from_blocks(rx, 48_000, clock, path.clone()).unwrap();
        // Opening a slow microphone, the encoder, starting the timeline.
        std::thread::sleep(Duration::from_millis(150));
        let beginning = Instant::now();
        recorder.begin();
        // The first block arrives at once: it is the sound at the start of the timeline.
        let blocks = tone(0.5, 48_000, beginning);
        let block_length = blocks[0].samples.len() as f64 / 2.0 / 48_000.0;
        for block in blocks {
            tx.send(block).unwrap();
        }
        // The clock counts from `begin` on, not from opening (however long a busy
        // machine took since).
        let elapsed = recorder.elapsed();
        let counted = Time::from_seconds((beginning.elapsed() + before_pause).as_secs_f64());
        assert!(elapsed <= counted, "{elapsed:?}, not {counted:?}");
        recorder.stop().unwrap();
        let at = first_loud(&path, 0.1);
        assert!(
            at <= block_length,
            "the voice starts {at} s into the file, not with it"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_recording_without_sound_leaves_no_file() {
        let path = out("silent.mka");
        let (_tx, rx) = unbounded();
        let recorder =
            VoiceRecorder::from_blocks(rx, 48_000, RecordingClock::start(), path.clone()).unwrap();
        assert!(!recorder.has_failed());
        assert!(matches!(recorder.stop(), Err(VoiceError::NoAudio)));
        assert!(!path.exists());
    }

    #[test]
    fn an_unwritable_file_is_reported_at_once() {
        let dir = out("blocked");
        std::fs::create_dir_all(dir.join("taken.mka")).unwrap();
        let (_tx, rx) = unbounded();
        let result =
            VoiceRecorder::from_blocks(rx, 48_000, RecordingClock::start(), dir.join("taken.mka"));
        assert!(result.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
