//! Stored-window controls only: generated hash input never reaches a decoder.
use super::*;
use crate::transcription_review::commands::Command;
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};

struct Preserved {
    project: Project,
    document: u64,
    owner: crate::scoped_editor::EditorOwner,
    epoch: u64,
    history: (u64, Option<u64>, Option<u64>, bool),
    selection: Vec<ct_model::ClipId>,
    playhead: Time,
    range: Option<(Time, Time)>,
    pin: *const verification::SourcePin,
}

impl Preserved {
    fn capture(app: &EditorApp) -> Self {
        Self {
            project: app.root_project().clone(),
            document: app.doc.instance_id(),
            owner: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            history: (
                app.doc.editor.revision(),
                app.doc.editor.undo_id(),
                app.doc.editor.redo_id(),
                app.doc.is_dirty(),
            ),
            selection: app.state.selection.clone(),
            playhead: app.state.playhead,
            range: app.state.timeline.range,
            pin: Arc::as_ptr(
                &app.transcription_review
                    .transcripts
                    .verified
                    .as_ref()
                    .unwrap()
                    .1,
            ),
        }
    }

    fn assert_current(&self, app: &EditorApp) {
        assert_eq!(app.root_project(), &self.project);
        assert_eq!(app.doc.instance_id(), self.document);
        assert_eq!(app.doc.editor.owner(), self.owner);
        assert_eq!(app.doc.editor.identity_epoch(), self.epoch);
        assert_eq!(
            (
                app.doc.editor.revision(),
                app.doc.editor.undo_id(),
                app.doc.editor.redo_id(),
                app.doc.is_dirty(),
            ),
            self.history
        );
        assert_eq!(app.state.selection, self.selection);
        assert_eq!(app.state.playhead, self.playhead);
        assert_eq!(app.state.timeline.range, self.range);
        assert_eq!(
            Arc::as_ptr(
                &app.transcription_review
                    .transcripts
                    .verified
                    .as_ref()
                    .unwrap()
                    .1
            ),
            self.pin
        );
        assert!(app.state.pending.is_none());
        assert!(app.transcription_review.transcripts.job.is_none());
        assert!(app.transcription_review.runtime.is_none());
        assert!(current(app).is_some());
    }
}

#[test]
fn actual_stored_window_discard_keep_and_confirm_restore_only_saved_reviewed_text() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let source_bytes = std::fs::read(&fixture.path).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 1400.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = fixture.app(ui.ctx());
                    app.state.playhead = Time::from_millis(3333);
                    app.state.timeline.range =
                        Some((Time::from_millis(3250), Time::from_millis(3750)));
                    app
                });
                update(app, ui.ctx());
                panel::show_window(app, ui.ctx());
            },
            None,
        );
    h.run_steps(3);
    let command = Command::DiscardCorrection;
    assert_eq!(command.stable_id(), "transcript.discard-correction");
    assert!(
        crate::palette_commands::all()
            .contains(&crate::palette_commands::Command::Transcription(command))
    );
    assert!(!command.enabled(h.state().as_ref().unwrap()));
    let verify = ct_i18n::tr("transcript-verify");
    h.get_by_role_and_label(Role::Button, &verify)
        .scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &verify).click();
    h.run_steps(3);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while h
        .state()
        .as_ref()
        .unwrap()
        .transcription_review
        .transcripts
        .job
        .is_some()
    {
        h.run_steps(1);
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    let before = Preserved::capture(h.state().as_ref().unwrap());
    let saved = fixture.record.analysis.segments[0].reviewed_text.clone();
    assert_ne!(saved, fixture.record.analysis.segments[0].original_text);
    let reviewed = ct_i18n::tr("transcript-reviewed");
    h.get_by_role_and_label(Role::MultilineTextInput, &reviewed)
        .scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::MultilineTextInput, &reviewed)
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::MultilineTextInput, &reviewed)
        .type_text(" unapplied local correction");
    h.run_steps(3);
    let draft = h
        .state()
        .as_ref()
        .unwrap()
        .transcription_review
        .transcripts
        .text
        .clone();
    assert!(draft.contains("unapplied local correction"));
    assert!(command.enabled(h.state().as_ref().unwrap()));
    before.assert_current(h.state().as_ref().unwrap());

    let discard = command.label();
    h.get_by_role_and_label(Role::Button, &discard)
        .scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &discard).click();
    h.run_steps(3);
    assert!(transition_pending(h.state().as_ref().unwrap()));
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .transcripts
            .text,
        draft
    );
    before.assert_current(h.state().as_ref().unwrap());
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-draft-switch-keep"))
        .click();
    h.run_steps(3);
    assert!(!transition_pending(h.state().as_ref().unwrap()));
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .transcripts
            .text,
        draft
    );
    before.assert_current(h.state().as_ref().unwrap());

    h.get_by_role_and_label(Role::Button, &discard).click();
    h.run_steps(3);
    assert!(transition_pending(h.state().as_ref().unwrap()));
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-leave-discard"))
        .click();
    h.run_steps(3);
    assert!(!transition_pending(h.state().as_ref().unwrap()));
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .transcripts
            .text,
        saved
    );
    before.assert_current(h.state().as_ref().unwrap());
    assert!(!command.enabled(h.state().as_ref().unwrap()));
    let ctx = h.ctx.clone();
    command.execute(h.state_mut().as_mut().unwrap(), &ctx);
    before.assert_current(h.state().as_ref().unwrap());
    assert!(!transition_pending(h.state().as_ref().unwrap()));
    assert_eq!(std::fs::read(&fixture.path).unwrap(), source_bytes);
}
