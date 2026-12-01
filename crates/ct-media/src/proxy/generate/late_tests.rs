//! Job-local checkpoints after real native phases. Injected errors prove cleanup
//! ordering; they are not claims that a physical disk/codec failure occurred.
use super::*;
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

struct Fixture {
    directory: PathBuf,
    source: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = (0..100)
            .find_map(|_| {
                let path = std::env::temp_dir().join(format!(
                    "ct-proxy-late-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match std::fs::create_dir(&path) {
                    Ok(()) => Some(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(error) => panic!("owned fixture reservation: {error}"),
                }
            })
            .expect("unique fixture directory");
        let fixture = Self {
            source: directory.join("source.mkv"),
            directory,
        };
        let mut writer = MediaWriter::create(
            &fixture.source,
            Some(&VideoSettings {
                encoder: "ffv1".into(),
                width: 32,
                height: 24,
                frame_rate: FrameRate::new(100, 1),
                rate: RateControl::Quality(0),
                keyframe_interval: Some(1),
                preset: None,
            }),
            None,
            &[],
        )
        .unwrap();
        for shade in [30, 70, 110, 150] {
            writer
                .write_video(&[shade, shade, shade, 255].repeat(32 * 24), 32, 24)
                .unwrap();
        }
        writer.finish().unwrap();
        fixture
    }

    fn output(&self) -> PathBuf {
        self.directory.join("output.mkv")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.directory).expect("release owned late-phase fixture");
    }
}

fn limits() -> Limits {
    Limits {
        max_output_bytes: 1024 * 1024,
        max_frames: 4,
    }
}

fn all_checkpoints() -> Vec<Checkpoint> {
    vec![
        Checkpoint::AfterFinish,
        Checkpoint::VerificationFrame(0),
        Checkpoint::VerificationFrame(1),
        Checkpoint::VerificationFrame(2),
        Checkpoint::VerificationFrame(3),
        Checkpoint::AfterSync,
    ]
}

fn assert_real_finished_video(path: &Path) {
    let info = crate::probe(path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    let mut decoder = VideoDecoder::open(path, Some(0)).unwrap();
    for ordinal in 0..4 {
        let frame = decoder.next_frame().unwrap().unwrap();
        assert_eq!(frame.pts, Time::from_millis(ordinal * 10));
        assert_eq!((frame.width, frame.height), (32, 24));
        assert!(
            frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
    }
    assert!(decoder.next_frame().unwrap().is_none());
}

#[test]
fn cancellation_after_finish_during_verification_and_after_sync_removes_owned_video() {
    for stop_at in [
        Checkpoint::AfterFinish,
        Checkpoint::VerificationFrame(1),
        Checkpoint::AfterSync,
    ] {
        let fixture = Fixture::new();
        let output = fixture.output();
        let source_before = std::fs::read(&fixture.source).unwrap();
        let cancelled = Cell::new(false);
        let mut seen = Vec::new();
        let mut progress_frames = 0;
        let result = generate_with_checkpoints(
            &fixture.source,
            0,
            &output,
            limits(),
            &|| cancelled.get(),
            |progress| progress_frames = progress.frames,
            |checkpoint| {
                seen.push(checkpoint);
                if checkpoint == Checkpoint::AfterFinish {
                    assert_real_finished_video(&output);
                }
                if checkpoint == stop_at {
                    cancelled.set(true);
                }
                Ok(())
            },
        );
        assert!(
            matches!(result, Err(ProxyError::Cancelled)),
            "phase {stop_at:?}: {result:?}"
        );
        assert_eq!(
            progress_frames, 4,
            "all original pictures reached the native writer"
        );
        let expected = all_checkpoints();
        let end = expected.iter().position(|phase| *phase == stop_at).unwrap();
        assert_eq!(seen, expected[..=end]);
        assert!(
            !output.exists(),
            "cancelled phase {stop_at:?} retained the owned video"
        );
        assert_eq!(std::fs::read(&fixture.source).unwrap(), source_before);
    }
}

#[test]
fn injected_late_io_errors_preserve_the_error_and_remove_only_owned_output() {
    for fail_at in [
        Checkpoint::AfterFinish,
        Checkpoint::VerificationFrame(1),
        Checkpoint::AfterSync,
    ] {
        let fixture = Fixture::new();
        let output = fixture.output();
        let foreign = fixture.directory.join("retained-sentinel");
        std::fs::write(&foreign, b"foreign to this generation").unwrap();
        let source_before = std::fs::read(&fixture.source).unwrap();
        let mut seen = Vec::new();
        let result = generate_with_checkpoints(
            &fixture.source,
            0,
            &output,
            limits(),
            &|| false,
            |_| {},
            |checkpoint| {
                seen.push(checkpoint);
                if checkpoint == Checkpoint::AfterFinish {
                    assert_real_finished_video(&output);
                }
                if checkpoint == fail_at {
                    return Err(ProxyError::Io(std::io::Error::other(
                        "injected late proxy error",
                    )));
                }
                Ok(())
            },
        );
        match result {
            Err(ProxyError::Io(error)) => {
                assert_eq!(error.kind(), std::io::ErrorKind::Other);
                assert_eq!(error.to_string(), "injected late proxy error");
            }
            other => panic!("phase {fail_at:?}: wrong returned error {other:?}"),
        }
        let expected = all_checkpoints();
        let end = expected.iter().position(|phase| *phase == fail_at).unwrap();
        assert_eq!(seen, expected[..=end]);
        assert!(
            !output.exists(),
            "failed phase {fail_at:?} retained the owned video"
        );
        assert_eq!(
            std::fs::read(&foreign).unwrap(),
            b"foreign to this generation"
        );
        assert_eq!(std::fs::read(&fixture.source).unwrap(), source_before);
    }
}

#[test]
fn successful_finalization_verifies_all_ordinals_before_retaining_the_bundle() {
    let fixture = Fixture::new();
    let output = fixture.output();
    let mut seen = Vec::new();
    let index = generate_with_checkpoints(
        &fixture.source,
        0,
        &output,
        limits(),
        &|| false,
        |_| {},
        |checkpoint| {
            seen.push(checkpoint);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(seen, all_checkpoints());
    assert_eq!(index.frame_count(), 4);
    assert_eq!(
        index.video_bytes(),
        std::fs::metadata(&output).unwrap().len()
    );
    assert_real_finished_video(&output);
}
