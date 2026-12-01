use super::*;
use ct_model::{Clip, ClipSource, MediaInfo, MediaItem, Project};
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};
use std::sync::atomic::AtomicBool;

struct Fixture {
    _directory: tempfile::TempDir,
    path: std::path::PathBuf,
    record: SourceTranscript,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("generated-selection-hash-input.bin");
        std::fs::write(
            &path,
            b"owned literal hash fixture; no audio device or model",
        )
        .unwrap();
        let mut record = word_selection::tests::record();
        record.analysis.fingerprint = verification::SourcePin::open(&path, &AtomicBool::new(false))
            .unwrap()
            .fingerprint()
            .clone();
        Self {
            _directory: directory,
            path,
            record,
        }
    }
    fn app(&self, ctx: &Context) -> EditorApp {
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: self.record.media,
            name: "Original-word selection".into(),
            path: self.path.clone(),
            cursor: None,
            info: MediaInfo {
                duration: ms(2000),
                container: "generated".into(),
                video: vec![],
                audio: vec![self.record.stream.clone()],
                file_size: self.record.analysis.fingerprint.bytes,
                is_still_image: false,
            },
            provenance: None,
        });
        project
            .transcripts
            .upsert(self.record.clone(), false)
            .unwrap();
        project.timeline.tracks[0].magnetic = false;
        let clip = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(3000),
                    ms(2000),
                    ClipSource::Media {
                        media: self.record.media,
                        video_stream: None,
                        audio_stream: Some(self.record.stream.index),
                    },
                    Time::ZERO,
                    Some(ms(2000)),
                ),
            )
            .unwrap();
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![clip]);
        self.verify(&mut app);
        app
    }
    fn verify(&self, app: &mut EditorApp) {
        super::super::open(app);
        super::super::select_record(app, self.record.id);
        let stamp = authority::Stamp::capture(app, self.record.id).unwrap();
        let pin = verification::SourcePin::open(&self.path, &AtomicBool::new(false)).unwrap();
        app.transcription_review.transcripts.verified = Some((stamp, Arc::new(pin)));
    }
    fn choose(&self, app: &mut EditorApp, index: usize, action: Action) {
        let id = self.record.word_ids[index];
        let segment = self.record.word(&id).unwrap().segment_index;
        super::super::select_segment(app, self.record.segment_ids[segment]);
        assert!(word_navigation::seek_word(app, id));
        assert!(execute(app, action));
    }
}
fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[test]
fn actual_word_mark_widgets_bridge_original_text_to_explicit_cut_apply_and_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 1800.0))
        .build_ui_state(
            |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| fixture.app(ui.ctx()));
                super::super::update(app, ui.ctx());
                // Use the actual two-window route, including its input layers.
                super::super::show_window(app, ui.ctx());
            },
            None,
        );
    h.run_steps(3);
    let before = h.state().as_ref().unwrap().root_project().clone();
    let undo = h.state().as_ref().unwrap().doc.editor.undo_id();
    let click = |h: &mut Harness<'_, Option<EditorApp>>, role, label: &str| {
        h.get_by_role_and_label(role, label).scroll_to_me();
        // ScrollIntoView animates; clicking the two-frame intermediate rect can
        // hit another row. Let the actual viewport settle before pointer input.
        h.run_steps(20);
        h.get_by_role_and_label(role, label).click();
        h.run_steps(2);
    };
    click(&mut h, Role::Button, "Rot");
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .transcripts
            .word,
        Some(fixture.record.word_ids[0]),
        "original-word pointer dispatch"
    );
    click(
        &mut h,
        Role::Button,
        &ct_i18n::tr("transcript-word-selection-first"),
    );
    assert_eq!(
        state(h.state().as_ref().unwrap()).first,
        Some(fixture.record.word_ids[0]),
        "first marker pointer dispatch"
    );
    assert!(selection(h.state().as_ref().unwrap()).is_none());
    assert!(!reviewed_cut::can_open(h.state().as_ref().unwrap()));
    super::super::select_segment(
        h.state_mut().as_mut().unwrap(),
        fixture.record.segment_ids[1],
    );
    h.run_steps(2);
    click(&mut h, Role::Button, "déjà");
    click(
        &mut h,
        Role::Button,
        &ct_i18n::tr("transcript-word-selection-last"),
    );
    let selected = selection(h.state().as_ref().unwrap()).unwrap();
    assert_eq!(selected.words.len(), 5);
    assert_eq!(
        selected
            .spans
            .iter()
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>(),
        ["Rot, Grün;\t blau", "Weiter — déjà"]
    );
    assert_eq!(h.state().as_ref().unwrap().root_project(), &before);
    assert_eq!(h.state().as_ref().unwrap().doc.editor.undo_id(), undo);
    click(&mut h, Role::Button, &ct_i18n::tr("transcript-cut-title"));
    let view = reviewed_cut::panel_view(h.state().as_ref().unwrap()).unwrap();
    assert_eq!((view.start, view.end), (None, None));
    assert_eq!(view.selected_text, ["Rot, Grün;\t blau", "Weiter — déjà"]);
    assert!(!view.can_apply);
    h.state_mut().as_mut().unwrap().state.playhead = ms(3500);
    click(
        &mut h,
        Role::Button,
        &ct_i18n::tr("transcript-cut-start-playhead"),
    );
    assert_eq!(
        reviewed_cut::panel_view(h.state().as_ref().unwrap())
            .unwrap()
            .start,
        Some(ms(3500)),
        "explicit start widget"
    );
    h.state_mut().as_mut().unwrap().state.playhead = ms(4500);
    click(
        &mut h,
        Role::Button,
        &ct_i18n::tr("transcript-cut-end-playhead"),
    );
    assert_eq!(
        reviewed_cut::panel_view(h.state().as_ref().unwrap())
            .unwrap()
            .end,
        Some(ms(4500)),
        "explicit end widget"
    );
    click(
        &mut h,
        Role::CheckBox,
        &ct_i18n::tr("transcript-cut-confirm"),
    );
    let ready = reviewed_cut::panel_view(h.state().as_ref().unwrap()).unwrap();
    assert!(
        ready.can_apply,
        "confirmed widget: start={:?} end={:?} confirmed={} error={:?}",
        ready.start, ready.end, ready.confirmed, ready.error
    );
    click(&mut h, Role::Button, &ct_i18n::tr("transcript-cut-apply"));
    let app = h.state_mut().as_mut().unwrap();
    let mut expected = before.clone();
    expected
        .timeline
        .delete_range(ms(3500), ms(4500), None, true)
        .unwrap();
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.root_project().transcripts, before.transcripts);
    assert!(selection(app).is_none());
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(selection(app).is_none());
    assert_eq!(
        std::fs::read(&fixture.path).unwrap(),
        b"owned literal hash fixture; no audio device or model"
    );
}

#[test]
fn same_mark_preserves_confirmed_review_but_changed_or_cleared_span_revokes_it() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let fixture = Fixture::new();
    let mut app = fixture.app(&ctx);
    fixture.choose(&mut app, 0, Action::MarkFirst);
    fixture.choose(&mut app, 2, Action::MarkLast);
    assert!(reviewed_cut::open(&mut app));
    assert!(reviewed_cut::set_boundary(
        &mut app,
        reviewed_cut::Boundary::Start,
        ms(3500)
    ));
    assert!(reviewed_cut::set_boundary(
        &mut app,
        reviewed_cut::Boundary::End,
        ms(4500)
    ));
    assert!(reviewed_cut::confirm(&mut app, true));
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(!execute(&mut app, Action::MarkLast));
    assert!(reviewed_cut::panel_view(&app).unwrap().can_apply);
    fixture.choose(&mut app, 1, Action::MarkLast);
    assert!(reviewed_cut::panel_view(&app).is_none());
    assert!(!reviewed_cut::apply(&mut app, &ctx));
    assert_eq!(selection(&app).unwrap().words.len(), 2);
    assert!(execute(&mut app, Action::Clear));
    assert!(!execute(&mut app, Action::Clear));
    assert!(selection(&app).is_none());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn reversed_or_interior_outside_trim_selection_never_authorizes_a_cut() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut fixture = Fixture::new();
    for (anchor, at) in fixture
        .record
        .analysis
        .word_points
        .as_mut()
        .unwrap()
        .anchors
        .iter_mut()
        .zip([100, 50, 120, 130, 140, 150])
    {
        anchor.native_point_cs = at;
    }
    let mut app = fixture.app(&ctx);
    app.doc
        .editor
        .apply_root_edit("Generated trim", |p| {
            let clip = &mut p.timeline.tracks[0].clips[0];
            clip.source_in = ms(750);
            clip.duration = ms(750);
            Ok(())
        })
        .unwrap();
    fixture.verify(&mut app);
    fixture.choose(&mut app, 2, Action::MarkFirst);
    fixture.choose(&mut app, 0, Action::MarkLast);
    assert!(selection(&app).is_none());
    assert!(!reviewed_cut::can_open(&app));
    assert!(execute(&mut app, Action::Clear));
    fixture.choose(&mut app, 0, Action::MarkFirst);
    fixture.choose(&mut app, 2, Action::MarkLast);
    assert!(
        selection(&app).is_none(),
        "interior green moment is outside selected trim"
    );
    assert!(!reviewed_cut::can_open(&app));
    assert!(!reviewed_cut::open(&mut app));
}

#[test]
fn selection_owner_transition_and_edit_undo_require_fresh_marks() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let fixture = Fixture::new();
    let mut app = fixture.app(&ctx);
    fixture.choose(&mut app, 0, Action::MarkFirst);
    fixture.choose(&mut app, 2, Action::MarkLast);
    let selected = app.state.selection.clone();
    app.set_selection(vec![]);
    app.set_selection(selected);
    assert!(selection(&app).is_none());
    assert!(!state(&app).marked());
    fixture.verify(&mut app);
    fixture.choose(&mut app, 0, Action::MarkFirst);
    fixture.choose(&mut app, 2, Action::MarkLast);
    app.doc
        .editor
        .apply_root_edit("Generated marker", |p| {
            p.timeline.add_marker(Time::ZERO, "Generated");
            Ok(())
        })
        .unwrap();
    assert!(app.doc.editor.undo());
    super::super::update(&mut app, &ctx);
    assert!(selection(&app).is_none());
    assert!(!state(&app).marked());
    fixture.verify(&mut app);
    fixture.choose(&mut app, 0, Action::MarkFirst);
    fixture.choose(&mut app, 2, Action::MarkLast);
    let project = app.root_project().clone();
    app.doc.editor = crate::scoped_editor::ScopedEditor::new(project);
    super::super::update(&mut app, &ctx);
    assert!(selection(&app).is_none());
    assert!(!state(&app).marked());
}
