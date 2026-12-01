//! The existing text-outline slot only; no glyph/font/shape rendering changes.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Annotation, Clip, Group, Project, Time,
    annotation::{LineEnd, Shadow, ShapeKind},
};
use egui::Context;

fn fixture() -> (Timeline, ClipId) {
    let mut a = Annotation::text("Retained literal text");
    a.size = [310.0, 180.0];
    a.style.fill = Some([20, 30, 40, 100]);
    a.style.stroke = Some(Stroke {
        color: [80, 90, 100, 255],
        width: 12.0,
        dashed: true,
    });
    a.style.shadow = Some(Shadow::default());
    a.style.corner_radius = -0.0;
    let t = a.text.as_mut().unwrap();
    t.padding = -0.0;
    t.line_height = 1.75;
    t.bold = true;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Annotation(Box::new(a)),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained text label".into());
    clip.transform
        .position
        .set_at(Time::from_millis(77), [4.0, 8.0], true);
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline.insert_clip(0, clip.clone()).unwrap();
    timeline.insert_clip(1, clip).unwrap();
    timeline.add_marker(Time::from_millis(500), "Retained marker");
    (timeline, id)
}
fn text(t: &mut Timeline) -> &mut TextBlock {
    let ClipSource::Annotation(a) = &mut t.tracks[0].clips[0].source else {
        panic!("text fixture")
    };
    a.text.as_mut().unwrap()
}
#[test]
fn text_outline_changes_only_slot_solid_set_replaces_legacy_dash_and_clear_retains_guards() {
    let (original, id) = fixture();
    for width in [500, 100_000] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        set(&mut actual, id, [1, 2, 3, 0], width).unwrap();
        text(&mut expected).outline = Some(Stroke {
            color: [1, 2, 3, 0],
            width: width as f32 / 1000.0,
            dashed: false,
        });
        assert_eq!(actual, expected);
        assert!(text(&mut actual).outline.is_some());
        let bytes = serde_json::to_vec(&actual).unwrap();
        set(&mut actual, id, [1, 2, 3, 0], width).unwrap();
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    let mut actual = original.clone();
    text(&mut actual).outline = Some(Stroke {
        color: [1, 2, 3, 255],
        width: 4.0,
        dashed: true,
    });
    let mut expected = actual.clone();
    text(&mut expected).outline.as_mut().unwrap().dashed = false;
    set(&mut actual, id, [1, 2, 3, 255], 4_000).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(text(&mut actual).padding.to_bits(), (-0.0_f32).to_bits());
    for width in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut actual = original.clone();
        text(&mut actual).outline = Some(Stroke {
            color: [1, 2, 3, 0],
            width,
            dashed: true,
        });
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    for width in [499, 100_001, u64::MAX] {
        let mut actual = original.clone();
        assert!(set(&mut actual, id, [255; 4], width).is_err());
        assert_eq!(actual, original);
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
                let ClipSource::Annotation(a) = &mut bad.tracks[0].clips[0].source else {
                    unreachable!()
                };
                a.kind = AnnotationKind::Line {
                    start: LineEnd::None,
                    end: LineEnd::Arrow,
                };
            }
            _ => {}
        }
        let before = bad.clone();
        assert!(set(&mut bad, target, [1, 2, 3, 255], 4_000).is_err());
        assert!(clear(&mut bad, target).is_err());
        assert_eq!(bad, before, "guard{reason}");
    }
}
fn op(id: ClipId) -> Edit {
    Edit::SetAnnotationTextOutline {
        clip: U64(id.0),
        color: [0, 0, 255, 255],
        width_millipixels: U64(4_000),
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
fn text_outline_scoped_actor_preserves_atomic_one_undo_noop_view_and_both_fixedpoint_guards() {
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
    let result = edits::apply(&mut app, &[op(id)], "Generated text outline").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::SetAnnotationTextOutline { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    text(expected.timeline.at_path_mut(&[group]).unwrap()).outline = Some(Stroke {
        color: [0, 0, 255, 255],
        width: 4.0,
        dashed: false,
    });
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal text outline")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::ClearAnnotationTextOutline { clip: U64(id.0) },
            op(ClipId(u64::MAX)),
        ],
        "Atomic refused outline",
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
    for operation in [op(id), Edit::ClearAnnotationTextOutline { clip: U64(id.0) }] {
        assert_eq!(
            edits::apply(&mut app, &[operation], "Refuse stale wrapper")
                .err()
                .unwrap()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(app.root_project(), &stale);
        assert_eq!(history(&app), stale_history);
    }
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        view
    );
}
