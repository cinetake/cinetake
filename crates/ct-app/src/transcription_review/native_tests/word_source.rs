//! Actual bounded word-mode app path; estimated moments are not cut boundaries.
use super::*;
use crate::transcription_review::transcripts;
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[test]
#[ignore = "explicit owned Turbo/word helper and frozen public EN input; run serially"]
fn actual_word_generate_cancel_save_undo_reopen_and_verified_widget_seek() {
    let mut f = Fixture::new();
    let model = PathBuf::from(
        std::env::var_os("CT_E22_WORD_MODEL")
            .expect("explicit existing approved Turbo model required"),
    );
    assert!(model.is_absolute());
    assert_eq!(
        hash(&model),
        "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1"
    );
    let vad = stage().join("native-inputs/models/ggml-silero-v6.2.0.bin");
    assert!(set_profile(
        &mut f.app,
        backend::ModelProfile::TurboWordPoints
    ));
    assert!(configure(&mut f.app, model, vad));
    let before = f.app.root_project().clone();
    let undo = f.app.doc.editor.undo_id();
    let selection = f.app.state.selection.clone();
    let range = f.app.state.timeline.range;
    let settings = serde_json::to_string(&f.app.settings).unwrap();

    // This is actual request delivery and owned forced retirement, not proof of
    // instrumented whisper entry or cooperative cancellation.
    assert!(start(&mut f.app, &f.ctx));
    f.wait(|r| r.phase == Phase::Recognizing);
    cancel(&mut f.app);
    assert!(!can_start(&f.app));
    f.wait(|r| r.phase == Phase::Cancelled && !r.is_busy());
    assert!(f.app.transcription_review.worker.is_none());
    assert_eq!(*f.app.root_project(), before);
    assert_eq!(f.app.doc.editor.undo_id(), undo);

    open(&mut f.app);
    let placeholder = EditorApp::new_without_playback(&f.ctx, f.app.settings.clone(), None, None);
    let app = std::mem::replace(&mut f.app, placeholder);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 1300.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                update(app, ui.ctx());
                show_window(app, ui.ctx());
            },
            app,
        );
    h.run_steps(3);
    assert!(
        !h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate-start"))
            .accesskit_node()
            .is_disabled()
    );
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate-start"))
        .scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate-start"))
        .click();
    h.run_steps(2);
    assert!(
        matches!(
            h.state().transcription_review.phase,
            Phase::Preparing | Phase::Starting | Phase::Recognizing | Phase::Ready
        ),
        "Start widget must dispatch generation immediately: {:?}, worker={}, can_start={}",
        h.state().transcription_review.phase,
        h.state().transcription_review.worker.is_some(),
        can_start(h.state())
    );
    let until = Instant::now() + Duration::from_secs(180);
    loop {
        h.run_steps(1);
        let r = &h.state().transcription_review;
        assert!(
            !matches!(r.phase, Phase::Failed | Phase::Stale),
            "{:?}",
            r.error
        );
        if r.phase == Phase::Ready && r.worker.is_none() {
            break;
        }
        assert!(
            Instant::now() < until,
            "word generation did not retire: {:?}, worker={}",
            r.phase,
            r.worker.is_some()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let analysis = h
        .state()
        .transcription_review
        .draft
        .as_ref()
        .unwrap()
        .accepted
        .analysis
        .as_ref()
        .unwrap();
    assert_eq!(analysis.timing.retained_start, PREFIX_FRAMES as u64);
    assert_eq!(
        analysis.timing.retained_end,
        (PREFIX_FRAMES + EN_FRAMES) as u64
    );
    assert_eq!(analysis.timing.source_origin, Time::ZERO);
    assert!(
        analysis
            .word_points
            .as_ref()
            .is_some_and(|p| !p.anchors.is_empty())
    );
    assert_eq!(*h.state().root_project(), before);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-save"))
        .scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-save"))
        .click();
    h.run_steps(3);
    let stored = h.state().root_project().transcripts.records()[0].clone();
    assert_eq!(h.state().root_project().required_version(), 26);
    let due = stored
        .word_ids
        .iter()
        .find(|id| stored.word_text(id) == Some("due"))
        .copied()
        .expect("literal native control contains due");
    // Frozen supported-DTW control supplies request-relative34240. The extra
    // source prefix is added once; the clip starts one tick before its first
    // retained sample, so the inverse at2x must ceil the final half tick.
    assert_eq!(
        stored.word_point(&due).unwrap(),
        Time((PREFIX_FRAMES as i64 + 34_240) * 44_100)
    );
    assert_eq!(h.state().root_project().timeline, before.timeline);
    assert_eq!(h.state().state.selection, selection);
    assert_eq!(h.state().state.timeline.range, range);
    let saved = h.state().root_project().clone();
    h.state_mut().execute(&f.ctx, Action::Undo);
    assert_eq!(*h.state().root_project(), before);
    assert_eq!(h.state().doc.editor.undo_id(), undo);
    h.state_mut().execute(&f.ctx, Action::Redo);
    assert_eq!(*h.state().root_project(), saved);
    assert_eq!(h.state().root_project().transcripts.records()[0], stored);

    let path = f.source.parent().unwrap().join("word-points.ctproj");
    h.state().root_project().save(&path).unwrap();
    let loaded = Project::load(&path).unwrap();
    assert_eq!(loaded.transcripts.records(), std::slice::from_ref(&stored));
    let mut app = EditorApp::new_without_playback(&f.ctx, h.state().settings.clone(), None, None);
    app.doc = Document::new(loaded.clone(), Some(path));
    app.media.reset_for(&loaded);
    let until = Instant::now() + Duration::from_secs(15);
    while app.media.is_busy() || app.media.is_settling() {
        app.media.poll(&f.ctx);
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    app.set_selection(selection);
    assert!(app.transcription_review.runtime.is_none());
    transcripts::open(&mut app);
    transcripts::select_record(&mut app, stored.id);
    let mut reopened = Harness::builder()
        .with_size(egui::vec2(1400.0, 1300.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                update(app, ui.ctx());
                transcripts::show_window(app, ui.ctx());
            },
            app,
        );
    reopened.run_steps(3);
    reopened
        .get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-verify"))
        .scroll_to_me();
    reopened.run_steps(3);
    reopened
        .get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-verify"))
        .click();
    let until = Instant::now() + Duration::from_secs(10);
    while !transcripts::word_navigation::can_seek(reopened.state(), due) {
        reopened.run_steps(1);
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    let history = reopened.state().doc.editor.undo_id();
    reopened
        .get_by_role_and_label(Role::Button, "due")
        .scroll_to_me();
    reopened.run_steps(3);
    reopened.get_by_role_and_label(Role::Button, "due").click();
    reopened.run_steps(2);
    assert_eq!(
        reopened.state().state.playhead,
        Time(START.ticks() + 34_240 * 22_050 + 1)
    );
    assert_eq!(reopened.state().doc.editor.undo_id(), history);
    assert_eq!(*reopened.state().root_project(), loaded);
    assert_eq!(
        serde_json::to_string(&reopened.state().settings).unwrap(),
        settings
    );
    let archive = f.source.parent().unwrap().join("word-points.ctpack");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    crate::project_package::pack(reopened.state().root_project(), &archive, &cancel, |_| {})
        .unwrap();
    let unpacked = crate::project_package::unpack(
        &archive,
        &f.source.parent().unwrap().join("word-unpacked"),
        &cancel,
        |_| {},
    )
    .unwrap();
    let unpacked = Project::load(&unpacked).unwrap();
    assert_eq!(
        unpacked.transcripts.records(),
        std::slice::from_ref(&stored)
    );
    assert_eq!(fs::read(&unpacked.media[0].path).unwrap(), f.source_bytes);
    assert_eq!(fs::read(&f.source).unwrap(), f.source_bytes);
    assert_eq!(fs::read(&f.saved).unwrap(), f.saved_bytes);
}
