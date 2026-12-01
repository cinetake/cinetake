use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{Annotation, Clip, Group, Project, Time};
use egui::Context;
fn fixture() -> (Project, ClipId) {
    let mut p = Project::default();
    let mut a = Annotation::text("Old text");
    a.text.as_mut().unwrap().bold = true;
    let id = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Annotation(Box::new(a)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    (p, id)
}
#[test]
fn annotation_text_changes_only_literal_text_and_refuses_missing_blocks_or_bounds() {
    let (original, id) = fixture();
    let text = " <b>literal & \"quote\"</b>\nNext line 界 ";
    let mut p = original.clone();
    update(&mut p.timeline, id, text).unwrap();
    let mut expected = original.clone();
    let ClipSource::Annotation(a) = &mut expected.timeline.tracks[0].clips[0].source else {
        panic!()
    };
    a.text.as_mut().unwrap().text = text.into();
    assert_eq!(p, expected);
    let bytes = serde_json::to_vec(&p).unwrap();
    update(&mut p.timeline, id, text).unwrap();
    assert_eq!(serde_json::to_vec(&p).unwrap(), bytes);
    update(&mut p.timeline, id, "").unwrap();
    for source in [
        ClipSource::Color([1; 4]),
        ClipSource::Annotation(Box::new(Annotation::shape(
            ct_model::annotation::ShapeKind::Rectangle,
            [1; 4],
        ))),
    ] {
        let mut bad = original.clone();
        bad.timeline.tracks[0].clips[0].source = source;
        let before = bad.clone();
        assert!(update(&mut bad.timeline, id, "new").is_err());
        assert_eq!(bad, before);
    }
    for text in ["x".repeat(MAX_TEXT_BYTES + 1), "bad\0value".into()] {
        let mut bad = original.clone();
        assert!(update(&mut bad.timeline, id, &text).is_err());
        assert_eq!(bad, original);
    }
    let mut bad = original.clone();
    bad.timeline.tracks[0].locked = true;
    let before = bad.clone();
    assert!(update(&mut bad.timeline, id, "Old text").is_err());
    assert_eq!(bad, before);
}
#[test]
fn annotation_text_focused_atomic_undo_noop_and_stale_parent_refusal() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (mut p, id) = fixture();
    let child = std::mem::replace(&mut p.timeline, ct_model::Timeline::with_tracks(1));
    let group = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(p, None);
    assert!(app.doc.editor.focus(vec![group]));
    let before = app.root_project().clone();
    let op = Edit::UpdateAnnotationText {
        clip: U64(id.0),
        text: "New\ntext".into(),
    };
    assert!(
        edits::apply(&mut app, std::slice::from_ref(&op), "Text")
            .unwrap()
            .changed
    );
    let changed = app.root_project().clone();
    let rev = app.doc.editor.revision();
    assert!(
        !edits::apply(&mut app, std::slice::from_ref(&op), "Equal")
            .unwrap()
            .changed
    );
    assert_eq!(app.doc.editor.revision(), rev);
    assert!(
        edits::apply(
            &mut app,
            &[
                op.clone(),
                Edit::UpdateAnnotationText {
                    clip: U64(u64::MAX),
                    text: "x".into()
                }
            ],
            "Rollback"
        )
        .is_err()
    );
    assert_eq!(app.root_project(), &changed);
    assert_eq!(app.doc.editor.revision(), rev);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &changed);
    app.doc.editor.apply_root_untracked(|p| {
        let c = &mut p.timeline.tracks[0].clips[0];
        c.duration = Time::from_millis(2000);
        c.source_len = Some(c.duration);
    });
    let stale = app.root_project().clone();
    assert!(edits::apply(&mut app, &[op], "Stale parent").is_err());
    assert_eq!(app.root_project(), &stale);
}
