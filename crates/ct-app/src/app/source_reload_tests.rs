//! Loading another document owns a fresh source snapshot, even with equal paths.

use super::*;
use ct_engine::audio_analysis::AnalysisKey;

use crate::media_replace::reload_tests::fixture;

#[test]
fn loading_equal_document_remeasures_current_bytes_and_resets_transport() {
    let fixture = fixture::Fixture::new();
    fixture.write(0.125);
    let project = fixture.project();
    let stream = project.media[0].info.audio[0].index;
    let key = AnalysisKey::of(&project, &project.timeline.tracks[0].clips[0]).unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_with_audio(&ctx, tests::settings(), None, None, || None);
    app.doc = Document::new(project.clone(), None);
    app.player.set_project(Arc::new(project.clone()));
    let previous = app.player.audio_analysis().clone();
    assert_eq!(previous.get_blocking(&key).peak, 0.125);
    // No background source reader is active before the owned fixture rewrite.
    fixture.write(-0.03125);
    fixture.assert_new_bytes();
    app.player.seek(Time::from_millis(250));
    app.player.play();
    app.load_document(Document::new(project.clone(), None));
    // Loading queues an owned waveform task. Let it close the generated source
    // before the test directory is removed, including on an assertion failure.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let waveform_done = loop {
        app.media.poll(&ctx);
        if app
            .media
            .get(ct_model::MediaId(1))
            .is_some_and(|item| item.stream_waveform(stream).is_some())
        {
            break true;
        }
        if std::time::Instant::now() >= deadline {
            break false;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    assert!(
        waveform_done,
        "owned waveform work completed before fixture cleanup"
    );
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.player.position(), Time::ZERO);
    assert!(!app.player.is_playing());
    assert!(!app.doc.is_dirty());
    assert_eq!(app.player.audio_analysis().get_blocking(&key).peak, 0.03125);
    assert_eq!(previous.get(&key).unwrap().peak, 0.125);
}
