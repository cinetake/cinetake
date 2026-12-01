//! The Windows adapter only polls native sources; scheduling/muxing stays portable.

use std::{
    fs::File,
    io::BufWriter,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use crossbeam_channel::Receiver;
use ct_media::MediaWriter;
use ct_model::{FrameRate, Time};

use super::{RecorderError, encoding_result};
use crate::{
    RecordingClock,
    audio::AudioBlock,
    markers::SharedCursorWriter,
    session::{SessionMux, VideoSample},
    webcam::{CameraFrame, CameraState, Webcam, WebcamError},
    win::LatestFrame,
};

pub(super) struct CameraInput {
    frames: Receiver<CameraFrame>,
    first: CameraFrame,
    pub rate: FrameRate,
}

pub(super) fn camera_input(camera: &Webcam, timeout: Duration) -> Result<CameraInput, WebcamError> {
    let frames = camera.subscribe();
    let deadline = Instant::now() + timeout;
    loop {
        match camera.state() {
            CameraState::Running { mode, .. } => {
                if let Some(first) = camera.latest() {
                    return Ok(CameraInput {
                        frames,
                        first,
                        rate: crate::webcam::standard_rate(mode.rate),
                    });
                }
            }
            CameraState::Failed(error) => return Err(error),
            CameraState::Stopped => return Err(WebcamError::Stopped),
            CameraState::Opening => {}
        }
        if Instant::now() >= deadline {
            return Err(WebcamError::NoPicture);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

impl CameraInput {
    pub fn size(&self) -> [u32; 2] {
        [self.first.width & !1, self.first.height & !1]
    }
}

pub(super) struct Inputs {
    pub latest: LatestFrame,
    pub rate: FrameRate,
    pub audio: Vec<(Receiver<AudioBlock>, u32)>,
    pub camera: Option<CameraInput>,
    pub clock: RecordingClock,
    pub stop: Arc<AtomicBool>,
    pub cursor: SharedCursorWriter<BufWriter<File>>,
    pub cursor_path: std::path::PathBuf,
    pub session: Option<crate::recovery::Session>,
}

pub(super) fn run(writer: MediaWriter, mut inputs: Inputs) -> Result<u64, RecorderError> {
    let mut rates = vec![inputs.rate];
    rates.extend(inputs.camera.as_ref().map(|camera| camera.rate));
    let mut mux = SessionMux::new(
        writer,
        rates,
        inputs.audio.iter().map(|(_, rate)| *rate).collect(),
    );
    let mut next = 0;
    let mut last_flush = Instant::now();
    let mut snapshots = SnapshotFailures::default();
    let mut first_camera = inputs.camera.as_ref().map(|camera| camera.first.clone());
    let encoded = (|| -> Result<(), RecorderError> {
        loop {
            let stopping = inputs.stop.load(Ordering::Acquire);
            for (index, (receiver, _)) in inputs.audio.iter().enumerate() {
                for block in receiver.try_iter().take(64) {
                    mux.captured_audio(index, &inputs.clock, &block)?;
                }
            }
            if !inputs.clock.is_paused()
                && let Some(first) = first_camera.take()
            {
                mux.video(1, picture(first, Time::ZERO))?;
            }
            if let Some(camera) = &mut inputs.camera {
                for frame in camera.frames.try_iter().take(8) {
                    if let Some(at) = inputs.clock.at(frame.captured) {
                        mux.video(1, picture(frame, at))?;
                    }
                }
            }
            if stopping {
                break;
            }
            if !inputs.clock.is_paused() {
                let at = inputs.clock.now();
                let due = inputs.rate.frame_at(at);
                if due >= next {
                    if let Some(frame) = inputs.latest.lock().ok().and_then(|frame| frame.clone()) {
                        mux.video(
                            0,
                            VideoSample {
                                at: inputs.rate.time_of_frame(due),
                                pixels: frame.bgra,
                                width: frame.width,
                                height: frame.height,
                            },
                        )?;
                    }
                    next = due + 1;
                }
            }
            if last_flush.elapsed() >= Duration::from_millis(500) {
                checkpoint(&mut mux, &inputs, &mut snapshots)?;
                last_flush = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        checkpoint(&mut mux, &inputs, &mut snapshots)?;
        Ok(())
    })();
    let end = inputs.clock.stop();
    let written = mux.frames();
    // A normal stop and an error both try to preserve already written pictures.
    let finished = mux.finish(end).map_err(RecorderError::from);
    encoding_result(written, encoded, finished)
}

/// Media and cursor flushes stay fatal: they are the recording itself. The recovery
/// snapshot only records how far they got, and repair re-validates the media anyway.
fn checkpoint(
    mux: &mut SessionMux,
    inputs: &Inputs,
    snapshots: &mut SnapshotFailures,
) -> Result<(), RecorderError> {
    let progress = mux.checkpoint()?;
    let mut cursor = inputs
        .cursor
        .lock()
        .map_err(|_| std::io::Error::other("the cursor logger stopped"))?;
    cursor.flush()?;
    let cursor_bytes = std::fs::metadata(&inputs.cursor_path)?.len();
    if let Some(session) = &inputs.session {
        snapshots.record(session.checkpoint(&progress, Some(cursor_bytes)));
    }
    Ok(())
}

/// A recovery snapshot that cannot be replaced (an antivirus scanner, indexer or
/// backup tool holding `checkpoint.json`) keeps the previous one and is retried
/// with the next checkpoint. Logged once per outage and then about once a minute.
#[derive(Debug, Default)]
struct SnapshotFailures(u64);

impl SnapshotFailures {
    fn record(&mut self, result: std::io::Result<()>) {
        match result {
            Ok(()) => {
                if self.0 > 0 {
                    log::info!(
                        "recovery checkpoint written again after {} failed attempts",
                        self.0
                    );
                }
                self.0 = 0;
            }
            Err(error) => {
                if self.0.is_multiple_of(120) {
                    log::warn!(
                        "recovery checkpoint not updated ({} failed attempts), recording continues: {error}",
                        self.0 + 1
                    );
                }
                self.0 = self.0.saturating_add(1);
            }
        }
    }
}

fn picture(frame: CameraFrame, at: Time) -> VideoSample {
    VideoSample {
        at,
        pixels: frame.bgra,
        width: frame.width,
        height: frame.height,
    }
}
