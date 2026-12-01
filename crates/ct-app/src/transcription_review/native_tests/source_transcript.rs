//! Real P4 output into persistent source data; no word-boundary truth is inferred.
use super::*;
use crate::transcription_review::transcripts;
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};
use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "explicit owned known-hash Small/R4 and Stage 1 public input; run serially"]
fn actual_native_save_source_transcript_reopen_without_models_correct_undo_and_ctpack() {
    let mut f = Fixture::new();
    let before = f.app.root_project().clone();
    let undo = f.app.doc.editor.undo_id();
    f.ready();
    let accepted = f
        .app
        .transcription_review
        .draft
        .as_ref()
        .unwrap()
        .accepted
        .clone();
    let evidence = accepted
        .analysis
        .as_ref()
        .expect("real worker retains raw evidence");
    assert_eq!(
        evidence.fingerprint.sha256,
        format!("{:x}", Sha256::digest(&f.source_bytes))
    );
    assert_eq!(evidence.fingerprint.bytes, f.source_bytes.len() as u64);
    assert_eq!(evidence.timing.retained_start, PREFIX_FRAMES as u64);
    assert_eq!(
        evidence.timing.retained_end,
        (PREFIX_FRAMES + EN_FRAMES) as u64
    );
    assert_eq!(evidence.segments.len(), 2);
    for (segment, (from, end, text)) in evidence
        .segments
        .iter()
        .zip([(16_960, 71_360, FIRST_TEXT), (71_360, 140_800, SECOND_TEXT)])
    {
        assert_eq!((segment.start_sample, segment.end_sample), (from, end));
        assert_eq!(segment.original_text, text);
    }
    let draft = f.app.transcription_review.draft.as_mut().unwrap();
    draft.rows[0].cue.text = "Reviewed source <literal> Б".into();
    draft.rows[1].included = false; // Caption-only flag cannot drop source evidence.
    assert!(transcripts::save_reviewed(&mut f.app, &f.ctx));
    assert!(!transcripts::save_reviewed(&mut f.app, &f.ctx));
    assert!(!can_apply(&f.app));
    let stored = f.app.root_project().transcripts.records()[0].clone();
    assert_eq!(stored.analysis.segments.len(), 2);
    assert_eq!(stored.analysis.segments[0].original_text, FIRST_TEXT);
    assert_eq!(
        stored.analysis.segments[0].reviewed_text,
        "Reviewed source <literal> Б"
    );
    assert_eq!(stored.analysis.segments[1], evidence.segments[1]);
    let mut expected = before.clone();
    expected.transcripts.upsert(stored.clone(), false).unwrap();
    assert_eq!(*f.app.root_project(), expected);
    let saved_undo = f.app.doc.editor.undo_id();
    assert_ne!(saved_undo, undo);
    f.app.execute(&f.ctx, Action::Undo);
    assert_eq!(*f.app.root_project(), before);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    f.app.execute(&f.ctx, Action::Redo);
    assert_eq!(*f.app.root_project(), expected);
    assert_eq!(f.app.doc.editor.undo_id(), saved_undo);
    f.protected();

    let path = f
        .source
        .parent()
        .unwrap()
        .join("new-source-transcript.ctproj");
    f.app.root_project().save(&path).unwrap();
    let loaded = Project::load(&path).unwrap();
    assert_eq!(loaded.transcripts.records(), std::slice::from_ref(&stored));
    let id = loaded.timeline.tracks[0].clips[0].id;
    let mut reopened = EditorApp::new_without_playback(&f.ctx, f.app.settings.clone(), None, None);
    reopened.doc = Document::new(loaded.clone(), Some(path));
    reopened.media.reset_for(&loaded);
    let until = Instant::now() + Duration::from_secs(15);
    while reopened.media.is_busy() || reopened.media.is_settling() {
        reopened.media.poll(&f.ctx);
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    reopened.set_selection(vec![id]);
    assert!(reopened.transcription_review.runtime.is_none());
    assert!(reopened.transcription_review.model.is_none());
    assert!(reopened.transcription_review.vad.is_none());
    transcripts::open(&mut reopened);
    transcripts::select_record(&mut reopened, stored.id);
    assert!(!transcripts::can_seek(&reopened));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 1200.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                update(app, ui.ctx());
                transcripts::show_window(app, ui.ctx());
            },
            reopened,
        );
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-verify"))
        .click();
    let until = Instant::now() + Duration::from_secs(10);
    while !transcripts::can_seek(h.state()) {
        h.run_steps(1);
        assert!(
            Instant::now() < until,
            "explicit source verification must complete"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let before_seek = h.state().doc.editor.undo_id();
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-seek"))
        .click();
    h.run_steps(2);
    assert_eq!(h.state().state.playhead, literal_cues()[0].start);
    assert_eq!(h.state().doc.editor.undo_id(), before_seek);
    assert_eq!(*h.state().root_project(), loaded);
    h.get_by_role_and_label(
        Role::MultilineTextInput,
        &ct_i18n::tr("transcript-reviewed"),
    )
    .click();
    h.run_steps(2);
    h.get_by_role_and_label(
        Role::MultilineTextInput,
        &ct_i18n::tr("transcript-reviewed"),
    )
    .type_text(" source correction");
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-correct"))
        .click();
    h.run_steps(2);
    let corrected = h.state().root_project().transcripts.records()[0].clone();
    assert!(
        corrected.analysis.segments[0]
            .reviewed_text
            .contains("source correction")
    );
    let mut corrected_expected = stored.clone();
    corrected_expected.analysis.segments[0].reviewed_text =
        corrected.analysis.segments[0].reviewed_text.clone();
    corrected_expected.edit_revision = 1;
    assert_eq!(corrected, corrected_expected);
    assert_eq!(h.state().project().timeline, loaded.timeline);
    h.state_mut().execute(&f.ctx, Action::Undo);
    assert_eq!(*h.state().root_project(), loaded);
    h.state_mut().execute(&f.ctx, Action::Redo);
    assert_eq!(
        h.state().root_project().transcripts.records(),
        std::slice::from_ref(&corrected)
    );

    let archive = f
        .source
        .parent()
        .unwrap()
        .join("new-source-transcript.ctpack");
    let cancel = AtomicBool::new(false);
    crate::project_package::pack(h.state().root_project(), &archive, &cancel, |_| {}).unwrap();
    let extracted = crate::project_package::unpack(
        &archive,
        &f.source.parent().unwrap().join("new-transcript-unpacked"),
        &cancel,
        |_| {},
    )
    .unwrap();
    let extracted = Project::load(&extracted).unwrap();
    assert_eq!(extracted.transcripts.records(), &[corrected]);
    assert_eq!(extracted.timeline, loaded.timeline);
    assert_eq!(fs::read(&extracted.media[0].path).unwrap(), f.source_bytes);
    f.protected();
}
