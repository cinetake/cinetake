use super::*;
use std::time::{Duration, Instant};

mod dismiss;
mod error_layout;

fn wait(state: &mut State) -> Option<PublishedRecording> {
    let until = Instant::now() + Duration::from_secs(10);
    let mut published = None;
    while state.is_busy() {
        if let Some(recording) = state.poll() {
            published = Some(recording);
        }
        assert!(Instant::now() < until, "recovery worker did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
    published
}

fn recorded(registry: &Registry, output: &std::path::Path) -> ct_capture::recovery::Session {
    use ct_media::{InputFormat, MediaWriter, RateControl, VideoSettings, VideoStream};
    let session = registry.begin(output).unwrap();
    let video = VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width: 32,
            height: 24,
            frame_rate: ct_model::FrameRate::FPS_30,
            rate: RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        },
        title: Some(ct_model::media::stream_title::SCREEN.into()),
        input: InputFormat::Rgba,
    };
    let mut writer = MediaWriter::create_recording(&session.paths().media, &[video], &[]).unwrap();
    for _ in 0..3 {
        writer
            .write_video(&[210, 30, 50, 255].repeat(32 * 24), 32, 24)
            .unwrap();
    }
    writer.finish().unwrap();
    let mut writer = ct_model::cursor::CursorWriter::new(
        std::fs::File::create(&session.paths().cursor).unwrap(),
        32,
        24,
    )
    .unwrap();
    writer.flush().unwrap();
    session
}

#[test]
fn discovery_excludes_active_leases_and_later_changes_no_files() {
    let dir = tempfile::tempdir().unwrap();
    let registry = Registry::new(dir.path().join("registry"));
    let session = recorded(&registry, &dir.path().join("Recording.mkv"));
    let media = std::fs::read(&session.paths().media).unwrap();
    let mut state = State::new(registry.clone());
    let ctx = egui::Context::default();
    state.discover(&ctx);
    assert!(wait(&mut state).is_none());
    assert!(!state.is_open());
    let path = session.paths().media.clone();
    drop(session);
    state.discover(&ctx);
    assert!(wait(&mut state).is_none());
    assert_eq!(state.candidates.len(), 1);
    assert!(state.is_open());
    state.later();
    assert!(!state.is_open());
    assert_eq!(std::fs::read(path).unwrap(), media);
    assert_eq!(registry.discover().unwrap().len(), 1);
}

#[test]
fn successful_handoff_retains_lease_until_the_caller_acknowledges() {
    let dir = tempfile::tempdir().unwrap();
    let registry = Registry::new(dir.path().join("registry"));
    let session = recorded(&registry, &dir.path().join("Recording.mkv"));
    let id = session.id().to_owned();
    drop(session);
    let ctx = egui::Context::default();
    let mut state = State::new(registry.clone());
    state.discover(&ctx);
    wait(&mut state);
    state.recover(&ctx, &id);
    let published = wait(&mut state).expect("recoverable file is returned");
    assert!(published.path.exists());
    assert!(
        registry.discover().unwrap().is_empty(),
        "handoff still holds the lease"
    );
    assert!(!state.is_open());
    assert!(state.is_settling());
    state.poll();
    state.poll();
    assert!(!state.is_settling());
    drop(published);
    let pending = registry.discover().unwrap();
    assert_eq!(
        pending.len(),
        1,
        "the service never acknowledges before editor adoption"
    );
    assert_eq!(pending[0].state, RecoveryState::PendingImport);
}

#[test]
fn cancel_after_publication_never_auto_imports_or_acknowledges() {
    let dir = tempfile::tempdir().unwrap();
    let registry = Registry::new(dir.path().join("registry"));
    let session = recorded(&registry, &dir.path().join("Recording.mkv"));
    let id = session.id().to_owned();
    let published = session.finish().unwrap();
    drop(session);
    let mut state = State::new(registry.clone());
    state.open = true;
    state.candidates = vec![RecoveryCandidate {
        id: id.clone(),
        output: published.path.clone(),
        state: RecoveryState::PendingImport,
    }];
    let (sender, receiver) = crossbeam_channel::bounded(1);
    sender
        .send(Ok(Completed::Recovered {
            id,
            recording: published,
        }))
        .unwrap();
    state.worker = Some(Worker {
        receiver,
        cancel: Arc::new(AtomicBool::new(false)),
        kind: WorkKind::Recover,
    });
    state.cancel();
    assert!(state.poll().is_none());
    assert!(!state.is_busy());
    assert_eq!(registry.discover().unwrap().len(), 1);
    assert!(state.error.is_none());
}

#[test]
fn stale_offers_cannot_import_a_recording_handled_by_another_instance() {
    for acknowledge in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::new(dir.path().join("registry"));
        let session = recorded(&registry, &dir.path().join("Recording.mkv"));
        let id = session.id().to_owned();
        let publication = session.finish().unwrap();
        let media = publication.path.clone();
        let cursor = publication.cursor_path.clone().unwrap();
        let media_bytes = std::fs::read(&media).unwrap();
        let cursor_bytes = std::fs::read(&cursor).unwrap();
        drop(publication);
        drop(session);

        let ctx = egui::Context::default();
        let mut first = State::new(registry.clone());
        let mut stale = State::new(Registry::new(registry.root().to_owned()));
        for state in [&mut first, &mut stale] {
            state.discover(&ctx);
            assert!(wait(state).is_none());
            assert_eq!(state.candidates[0].state, RecoveryState::PendingImport);
        }

        if acknowledge {
            first.recover(&ctx, &id);
            let recording = wait(&mut first).expect("first offer is actionable");
            recording.acknowledge().unwrap();
        } else {
            first.dismiss(&ctx, vec![id.clone()]);
            assert!(wait(&mut first).is_none());
        }
        assert!(registry.discover().unwrap().is_empty());
        assert!(stale.is_open());
        let journal = registry.root().join(&id).join("journal.jsonl");
        let journal_bytes = std::fs::read(&journal).unwrap();

        stale.recover(&ctx, &id);
        assert!(wait(&mut stale).is_none());
        assert!(stale.candidates.is_empty());
        assert!(!stale.is_open());
        assert!(stale.error.is_none());
        assert_eq!(std::fs::read(&media).unwrap(), media_bytes);
        assert_eq!(std::fs::read(&cursor).unwrap(), cursor_bytes);
        assert_eq!(std::fs::read(journal).unwrap(), journal_bytes);
    }
}

#[test]
fn discovery_errors_and_failed_claims_remain_reviewable() {
    let dir = tempfile::tempdir().unwrap();
    let invalid = dir.path().join("not-a-directory");
    std::fs::write(&invalid, b"keep").unwrap();
    let mut state = State::new(Registry::new(invalid.clone()));
    let ctx = egui::Context::default();
    state.discover(&ctx);
    assert!(wait(&mut state).is_none());
    assert!(state.error.is_some());
    assert!(state.is_open());
    assert_eq!(std::fs::read(invalid).unwrap(), b"keep");
    state.later();
    assert!(!state.is_open());
}
