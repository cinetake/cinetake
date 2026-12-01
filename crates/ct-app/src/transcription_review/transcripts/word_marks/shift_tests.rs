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
        let path = directory.path().join("shift-selection-generated-input.bin");
        std::fs::write(
            &path,
            b"owned generated identity; no decoded audio or device",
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
            name: "Original words".into(),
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
}
fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[test]
fn actual_shift_word_click_preserves_anchor_reverses_and_crosses_segments_without_history() {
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
                super::super::show_window(app, ui.ctx());
            },
            None,
        );
    h.run_steps(3);
    let before = h.state().as_ref().unwrap().root_project().clone();
    let undo = h.state().as_ref().unwrap().doc.editor.undo_id();
    let click = |h: &mut Harness<'_, Option<EditorApp>>, text: &str, shift: bool| {
        h.get_by_role_and_label(Role::Button, text).scroll_to_me();
        h.run_steps(20);
        let node = h.get_by_role_and_label(Role::Button, text);
        if shift {
            node.click_modifiers(egui::Modifiers::SHIFT);
        } else {
            node.click();
        }
        h.run_steps(2);
    };
    click(&mut h, "blau", false);
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .transcripts
            .word,
        Some(fixture.record.word_ids[2])
    );
    assert!(selection(h.state().as_ref().unwrap()).is_none());
    assert!(!state(h.state().as_ref().unwrap()).marked());
    click(&mut h, "Rot", true);
    assert_eq!(
        selection(h.state().as_ref().unwrap()).unwrap().words,
        fixture.record.word_ids[..=2]
    );
    assert_eq!(
        state(h.state().as_ref().unwrap()).anchor,
        Some(fixture.record.word_ids[2])
    );
    click(&mut h, "Grün", true);
    assert_eq!(
        selection(h.state().as_ref().unwrap()).unwrap().words,
        fixture.record.word_ids[1..=2]
    );
    assert_eq!(
        state(h.state().as_ref().unwrap()).anchor,
        Some(fixture.record.word_ids[2])
    );
    super::super::select_segment(
        h.state_mut().as_mut().unwrap(),
        fixture.record.segment_ids[1],
    );
    h.run_steps(2);
    click(&mut h, "vu", true);
    let app = h.state().as_ref().unwrap();
    let chosen = selection(app).unwrap();
    assert_eq!(chosen.words, fixture.record.word_ids[2..]);
    assert_eq!(
        chosen
            .spans
            .iter()
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>(),
        ["blau", "Weiter — déjà vu"]
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(app.state.playhead, ms(3500)); // Existing equal native moments, not inferred ends.
    assert_eq!(
        std::fs::read(&fixture.path).unwrap(),
        b"owned generated identity; no decoded audio or device"
    );
}

#[test]
fn shift_noop_preserves_review_but_changed_span_and_stale_anchor_cannot_apply_it() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let fixture = Fixture::new();
    let mut app = fixture.app(&ctx);
    let ids = &fixture.record.word_ids;
    assert!(click_word(&mut app, ids[1], true)); // No prior anchor: explicit one-word selection.
    assert_eq!(selection(&app).unwrap().words, [ids[1]]);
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
    assert!(reviewed_cut::preview(&mut app));
    let shown = app.state.timeline.range;
    assert!(click_word(&mut app, ids[1], true));
    assert_eq!(app.state.timeline.range, shown);
    assert!(reviewed_cut::can_clear_preview(&app));
    assert!(reviewed_cut::panel_view(&app).unwrap().can_apply);
    reviewed_cut::clear_preview(&mut app);
    let before = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    let range = Some((ms(3250), ms(4750)));
    app.state.timeline.range = range;
    assert!(click_word(&mut app, ids[1], true));
    assert!(reviewed_cut::panel_view(&app).unwrap().can_apply);
    assert_eq!(app.state.timeline.range, range);
    // Ordinary navigation changes only the extension anchor, not existing marks.
    assert!(click_word(&mut app, ids[2], false));
    assert_eq!(selection(&app).unwrap().words, [ids[1]]);
    assert!(reviewed_cut::panel_view(&app).unwrap().can_apply);
    assert!(click_word(&mut app, ids[1], true));
    assert_eq!(selection(&app).unwrap().words, ids[1..=2]);
    assert!(reviewed_cut::panel_view(&app).is_none());
    assert!(!reviewed_cut::apply(&mut app, &ctx));
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert!(execute(&mut app, Action::Clear));
    assert!(state(&app).anchor.is_none());
    assert!(!click_word(
        &mut app,
        TranscriptWordId::from_bytes([99; 16]).unwrap(),
        true
    ));
    assert!(click_word(&mut app, ids[0], false));
    let selection = app.state.selection.clone();
    app.set_selection(vec![]);
    app.set_selection(selection);
    assert!(state(&app).anchor.is_none());
    assert!(!click_word(&mut app, ids[1], true));
    fixture.verify(&mut app);
    assert!(click_word(&mut app, ids[0], false));
    app.doc
        .editor
        .apply_root_edit("Generated locked track", |p| {
            p.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
    let locked = app.root_project().clone();
    let locked_history = app.doc.editor.undo_id();
    assert!(!click_word(&mut app, ids[1], true));
    assert!(state(&app).anchor.is_none());
    assert_eq!(app.root_project(), &locked);
    assert_eq!(app.doc.editor.undo_id(), locked_history);
}
