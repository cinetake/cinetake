use super::*;
use crate::test_failure_artifacts::FailureArtifacts;
use ct_model::{Clip, ClipSource, MediaId, MediaItem};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

struct Fixture {
    directory: FailureArtifacts,
    original: Arc<Project>,
    after: Arc<Project>,
    pin: Arc<verification::SourcePin>,
}
impl Fixture {
    fn new() -> Self {
        let directory = FailureArtifacts::new("ct-reviewed-cut-audition-");
        let path = directory.path().join("two-levels.wav");
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&16_420_u32.to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&16_000_u32.to_le_bytes());
        bytes.extend_from_slice(&32_000_u32.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&16_384_u32.to_le_bytes());
        for frame in 0..8_192 {
            let sample: i16 = if frame < 3_072 { 4_096 } else { 8_192 };
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();
        let info = ct_media::probe(&path).unwrap();
        assert_eq!(info.audio.len(), 1);
        assert_eq!(info.audio[0].index, 0);
        assert_eq!(info.audio[0].sample_rate, 16_000);
        let pin = Arc::new(verification::SourcePin::open(&path, &AtomicBool::new(false)).unwrap());
        let mut original = Project::default();
        original.media.push(MediaItem {
            id: MediaId(1),
            name: "literal two-level source".into(),
            path,
            info,
            cursor: None,
            provenance: None,
        });
        original.timeline.tracks[0].magnetic = false;
        original
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_samples(8_192, 16_000),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(0),
                    },
                    Time::ZERO,
                    Some(Time::from_samples(8_192, 16_000)),
                ),
            )
            .unwrap();
        let mut after = original.clone();
        // Exact disposable draft after removing its first 2,048 source frames.
        after.timeline.tracks[0].clips[0].source_in = Time::from_samples(2_048, 16_000);
        after.timeline.tracks[0].clips[0].duration = Time::from_samples(6_144, 16_000);
        after.timeline.validate().unwrap();
        Self {
            directory,
            original: Arc::new(original),
            after: Arc::new(after),
            pin,
        }
    }

    fn start(
        &self,
        session: &mut Session,
        version: Version,
        ctx: &Context,
    ) -> ct_audio::ManualDevice {
        let (output, sink, device) = ct_audio::manual_output(16_000);
        session
            .start(
                Arc::clone(&self.original),
                Arc::clone(&self.after),
                // Independent literal ceil/ceil grid: source frames 1..2050.
                Time(1)..Time(2_049 * 44_100 + 1),
                Arc::clone(&self.pin),
                output,
                sink,
                version,
                ctx,
            )
            .unwrap();
        device
    }

    fn close(self) {
        drop(self.pin);
        drop(self.original);
        drop(self.after);
        self.directory.close().unwrap();
    }
}

fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !ready() {
        assert!(Instant::now() < deadline, "owned render did not retire");
        std::thread::yield_now();
    }
}

#[test]
fn before_after_use_exact_draft_pcm_and_wait_for_the_last_manual_frame() {
    let fixture = Fixture::new();
    let original = fixture.original.as_ref().clone();
    let after = fixture.after.as_ref().clone();
    let ctx = Context::default();
    let mut session = Session::default();
    assert_eq!(session.phase(), Phase::Idle);
    for version in [Version::Before, Version::After] {
        let mut device = fixture.start(&mut session, version, &ctx);
        assert_eq!(session.phase(), Phase::Rendering);
        assert_eq!(device.ready_frames(), 0);
        wait(|| session.pending.as_ref().unwrap().is_finished());
        session.poll(true, &ctx);
        assert_eq!(session.phase(), Phase::Playing);
        assert!(session.pending.is_none(), "native worker has joined");
        assert_eq!(device.ready_frames(), 2_049);
        let mut samples = vec![0.0; 2_048 * 2];
        device.pull(&mut samples);
        session.poll(true, &ctx);
        assert_eq!(session.phase(), Phase::Playing, "one frame is still queued");
        let mut tail = [0.0; 2];
        device.pull(&mut tail);
        samples.extend(tail);
        session.poll(true, &ctx);
        assert_eq!(session.phase(), Phase::Finished);
        assert!(!session.busy());
        for (frame, stereo) in samples.as_chunks::<2>().0.iter().enumerate() {
            let expected = if version == Version::After && frame >= 1_023 {
                0.25
            } else {
                0.125
            };
            assert_eq!(*stereo, [expected, expected], "{version:?} frame {frame}");
        }
        assert_eq!(Arc::strong_count(&fixture.pin), 1);
        let mut silent = [1.0; 8];
        device.pull(&mut silent);
        assert_eq!(silent, [0.0; 8]);
    }
    assert_eq!(fixture.original.as_ref(), &original);
    assert_eq!(fixture.after.as_ref(), &after);
    drop(session);
    fixture.close();
}

#[test]
fn cancellation_and_stale_completed_results_cannot_publish_or_replace_unjoined_work() {
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut session = Session::default();
    let mut device = fixture.start(&mut session, Version::Before, &ctx);
    wait(|| session.pending.as_ref().unwrap().is_finished());
    session.stop();
    assert_eq!(session.phase(), Phase::Cancelling);
    assert!(session.busy(), "completed work still needs its actual Join");
    assert_eq!(Arc::strong_count(&fixture.pin), 2);
    let (output, sink, mut refused_device) = ct_audio::manual_output(16_000);
    assert!(
        session
            .start(
                Arc::clone(&fixture.original),
                Arc::clone(&fixture.after),
                Time::ZERO..Time::from_millis(100),
                Arc::clone(&fixture.pin),
                output,
                sink,
                Version::After,
                &ctx,
            )
            .is_err()
    );
    assert_eq!(session.phase(), Phase::Cancelling);
    session.poll(true, &ctx);
    assert_eq!(session.phase(), Phase::Stopped);
    assert!(!session.busy());
    assert_eq!(Arc::strong_count(&fixture.pin), 1);
    let mut silent = [1.0; 32];
    device.pull(&mut silent);
    assert_eq!(silent, [0.0; 32]);
    silent.fill(1.0);
    refused_device.pull(&mut silent);
    assert_eq!(silent, [0.0; 32]);

    let mut device = fixture.start(&mut session, Version::After, &ctx);
    wait(|| session.pending.as_ref().unwrap().is_finished());
    // Even an already completed pair is stale before its first publication.
    session.poll(false, &ctx);
    session.poll(true, &ctx);
    assert_eq!(session.phase(), Phase::Stopped);
    assert!(!session.busy());
    assert!(session.active.is_none());
    silent.fill(1.0);
    device.pull(&mut silent);
    assert_eq!(silent, [0.0; 32]);

    let device = fixture.start(&mut session, Version::Before, &ctx);
    wait(|| session.pending.as_ref().unwrap().is_finished());
    session.poll(true, &ctx);
    assert!(device.ready_frames() > 0);
    session.poll(false, &ctx);
    assert_eq!(session.phase(), Phase::Stopped);
    assert_eq!(
        device.ready_frames(),
        0,
        "stale playback clears its own tail"
    );
    drop(session);
    fixture.close();
}

#[test]
fn final_drop_retires_captured_source_and_projects_without_publishing_output() {
    let Fixture {
        directory,
        original,
        after,
        pin,
    } = Fixture::new();
    let weak_pin = Arc::downgrade(&pin);
    let weak_original = Arc::downgrade(&original);
    let weak_after = Arc::downgrade(&after);
    let ctx = Context::default();
    let (output, sink, mut device) = ct_audio::manual_output(16_000);
    let mut session = Session::default();
    session
        .start(
            original,
            after,
            Time::ZERO..Time::from_millis(100),
            pin,
            output,
            sink,
            Version::Before,
            &ctx,
        )
        .unwrap();
    drop(session);
    let mut silent = [1.0; 32];
    device.pull(&mut silent);
    assert_eq!(silent, [0.0; 32]);
    // Capture is dropped by the established retirement owner only after the
    // render's Join. This does not claim a wall-clock deadline for native calls.
    wait(|| {
        weak_pin.upgrade().is_none()
            && weak_original.upgrade().is_none()
            && weak_after.upgrade().is_none()
    });
    directory.close().unwrap();
}
