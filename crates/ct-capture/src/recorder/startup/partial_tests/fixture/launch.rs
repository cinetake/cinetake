//! Keep real FFmpeg ownership entirely on the generated encoder thread.

use super::*;
use ct_media::{InputFormat, MediaWriter, RateControl, VideoSettings, VideoStream};
use ct_model::FrameRate;

pub(super) fn worker(
    session: crate::recovery::Session,
    cursor: Writer,
    clock: RecordingClock,
    stop: Arc<AtomicBool>,
    terminal: mpsc::Sender<Outcome>,
) -> Encoder {
    std::thread::Builder::new()
        .name("generated-startup-encoder".into())
        .spawn(move || {
            let result = (move || {
                let video = VideoStream {
                    settings: VideoSettings {
                        encoder: "ffv1".into(),
                        width: 16,
                        height: 16,
                        frame_rate: FrameRate::FPS_30,
                        rate: RateControl::Quality(0),
                        keyframe_interval: Some(10),
                        preset: None,
                    },
                    title: Some(ct_model::media::stream_title::SCREEN.into()),
                    input: InputFormat::Bgra,
                };
                let writer = MediaWriter::create_recording(&session.paths().media, &[video], &[])
                    .map_err(RecorderError::from)?;
                let cursor_path = session.paths().cursor.clone();
                crate::recorder::worker::run(
                    writer,
                    crate::recorder::worker::Inputs {
                        latest: Default::default(),
                        rate: FrameRate::FPS_30,
                        audio: Vec::new(),
                        camera: None,
                        clock,
                        stop,
                        cursor,
                        cursor_path,
                        session: Some(session),
                    },
                )
            })();
            // worker::run has returned: its writer/Inputs and their cursor/session
            // ownership have been dropped before this result becomes observable.
            let notification = result.as_ref().copied().map_err(ToString::to_string);
            let _ = terminal.send(notification);
            result
        })
        .expect("spawn the owned generated encoder")
}
