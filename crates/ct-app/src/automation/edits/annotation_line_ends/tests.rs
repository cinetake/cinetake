//! Ordinary Line marker fields, preserved sketch/style/keys and existing scoped history.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Annotation, Clip, Group, Project, Time,
    annotation::{Shadow, ShapeKind},
    sketch::Sketch,
};
use egui::Context;

fn fixture() -> (Timeline, ClipId) {
    let mut a = Annotation::arrow([20, 30, 40, 200]);
    a.size = [310.0, 80.0];
    a.style.shadow = Some(Shadow::default());
    a.style.corner_radius = -0.0;
    a.sketch = Some(Sketch::new(Time::from_millis(800)));
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Annotation(Box::new(a)),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained line label".into());
    clip.transform
        .position
        .set_at(Time::from_millis(77), [4.0, 8.0], true);
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline.insert_clip(0, clip.clone()).unwrap();
    timeline.insert_clip(1, clip).unwrap();
    timeline.add_marker(Time::from_millis(500), "Retained marker");
    (timeline, id)
}
fn annotation(t: &mut Timeline) -> &mut Annotation {
    let ClipSource::Annotation(a) = &mut t.tracks[0].clips[0].source else {
        panic!("line fixture")
    };
    a
}
#[test]
fn line_ends_changes_only_markers_preserves_sketch_and_noop_and_refuses_freehand_or_wrong_owner_slot()
 {
    let (original, id) = fixture();
    for (start, end, expected_start, expected_end) in [
        (
            AnnotationLineEnd::Arrow,
            AnnotationLineEnd::Dot,
            LineEnd::Arrow,
            LineEnd::Dot,
        ),
        (
            AnnotationLineEnd::Dot,
            AnnotationLineEnd::None,
            LineEnd::Dot,
            LineEnd::None,
        ),
        (
            AnnotationLineEnd::None,
            AnnotationLineEnd::Arrow,
            LineEnd::None,
            LineEnd::Arrow,
        ),
    ] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        annotation(&mut expected).kind = AnnotationKind::Line {
            start: expected_start,
            end: expected_end,
        };
        set(&mut actual, id, start, end).unwrap();
        assert_eq!(actual, expected);
        let bytes = serde_json::to_vec(&actual).unwrap();
        set(&mut actual, id, start, end).unwrap();
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
        assert_eq!(
            annotation(&mut actual).style.corner_radius.to_bits(),
            (-0.0_f32).to_bits()
        );
    }
    for reason in 0..6 {
        let mut bad = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => bad.tracks[1].clips[0].id = id,
            2 => bad.tracks[0].locked = true,
            3 => bad.tracks[0].clips[0].source = ClipSource::Color([255; 4]),
            4 => {
                bad.tracks[0].clips[0].source = ClipSource::Annotation(Box::new(Annotation::shape(
                    ShapeKind::Rectangle,
                    [255; 4],
                )))
            }
            5 => {
                bad.tracks[0].clips[0].source =
                    ClipSource::Annotation(Box::new(Annotation::freehand(
                        vec![[0.0, 0.2], [1.0, 0.8]],
                        [120.0, 80.0],
                        [255; 4],
                        3.0,
                    )))
            }
            _ => {}
        }
        let before = bad.clone();
        assert!(
            set(
                &mut bad,
                target,
                AnnotationLineEnd::None,
                AnnotationLineEnd::Arrow
            )
            .is_err()
        );
        assert_eq!(bad, before, "guard{reason}");
    }
}
fn op(id: ClipId) -> Edit {
    Edit::SetAnnotationLineEnds {
        clip: U64(id.0),
        start: AnnotationLineEnd::Dot,
        end: AnnotationLineEnd::None,
    }
}
fn history(a: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        a.doc.editor.revision(),
        a.doc.editor.undo_id(),
        a.doc.editor.redo_id(),
        a.doc.is_dirty(),
    )
}
#[test]
fn line_ends_focused_actor_preserves_atomic_one_undo_noop_view_and_fixedpoint_guard() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (child, id) = fixture();
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    assert!(app.doc.editor.focus(vec![group]));
    app.state.selection = vec![id];
    app.state.playhead = Time(7);
    app.state.timeline.range = Some((Time(1), Time(8)));
    let original = app.root_project().clone();
    let before = history(&app);
    let view = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let result = edits::apply(&mut app, &[op(id)], "Generated line ends").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::SetAnnotationLineEnds { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    annotation(expected.timeline.at_path_mut(&[group]).unwrap()).kind = AnnotationKind::Line {
        start: LineEnd::Dot,
        end: LineEnd::None,
    };
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal line ends")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::SetAnnotationLineEnds {
                clip: U64(id.0),
                start: AnnotationLineEnd::Arrow,
                end: AnnotationLineEnd::Dot,
            },
            op(ClipId(u64::MAX)),
        ],
        "Atomic refused line ends",
    )
    .err()
    .unwrap();
    assert_eq!((failed.code, failed.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &changed);
    assert_eq!(history(&app), changed_history);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), before.1);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &changed);
    app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        let c = &mut p.timeline.tracks[at.track].clips[at.index];
        c.duration = Time::from_millis(3000);
        c.source_len = Some(c.duration);
    });
    let stale = app.root_project().clone();
    let stale_history = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[op(id)], "Refuse stale wrapper")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale);
    assert_eq!(history(&app), stale_history);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        view
    );
}
