//! Actual ordinary Files import/adoption binds the first global audio stream.
//! This is app/controller admission, not native recognizer acceptance.
use super::*;

use crate::p4_joint_stream as joint;

#[test]
fn ordinary_video_file_import_and_timeline_add_keep_first_global_audio_for_captions() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let input = joint::Fixture::new();
    let source = input.source();
    let source_bytes = std::fs::read(&source).unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let empty = app.root_project().clone();
    assert!(empty.media.is_empty());
    app.import_files(vec![source.clone()]);
    let deadline = Instant::now() + std::time::Duration::from_secs(15);
    while app.media.is_busy() || app.media.is_settling() {
        app.media.poll(&ctx);
        assert!(
            Instant::now() < deadline,
            "generated ordinary import must finish probing"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    app.adopt_imported_media();
    assert_eq!(app.root_project().media.len(), 1);
    let item = &app.root_project().media[0];
    assert_eq!(item.path, source);
    assert_eq!(
        item.info.video.iter().map(|s| s.index).collect::<Vec<_>>(),
        [0]
    );
    assert_eq!(
        item.info.audio.iter().map(|s| s.index).collect::<Vec<_>>(),
        [1, 2]
    );
    let media_id = item.id;
    assert_eq!(
        app.media.get(media_id).unwrap().status,
        crate::media_library::EntryStatus::Ready
    );
    let id = app.add_media_to_timeline(media_id, 0, Time::ZERO).unwrap();
    assert_eq!(
        app.project().timeline.clip(id).unwrap().source,
        ClipSource::Media {
            media: media_id,
            video_stream: Some(0),
            audio_stream: Some(1),
        }
    );
    app.set_selection(vec![id]);
    let model = input.path("mock-import-model.bin");
    let vad = input.path("mock-import-vad.bin");
    std::fs::write(&model, b"injected admission only, no GGML model").unwrap();
    std::fs::write(&vad, b"injected admission only, no VAD model").unwrap();
    assert!(crate::transcription_review::configure(&mut app, model, vad));
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(
        crate::transcription_review::can_start(&app),
        "P4_ORDINARY_VIDEO_IMPORT_BOUND_GLOBAL_ONE_START_ROUTE_MISSING"
    );
    assert_eq!(
        app.root_project(),
        &before,
        "eligibility does not edit model"
    );
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    app.execute(&ctx, Action::Undo);
    assert_eq!(
        app.root_project().media.len(),
        1,
        "timeline Add is one ordinary Undo after import"
    );
    assert!(
        app.root_project()
            .timeline
            .tracks
            .iter()
            .all(|track| track.clips.is_empty())
    );
    app.execute(&ctx, Action::Undo);
    assert_eq!(
        app.root_project(),
        &empty,
        "import remains its own earlier ordinary Undo"
    );
    app.execute(&ctx, Action::Redo);
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.root_project(), &before);
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
}
