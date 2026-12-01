//! Existing annotation fields and scoped actor only; no resources or rendering.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Clip, Group, Project, Time,
    annotation::{EffectKind, Shadow, Stroke},
    sketch::Sketch,
};
use egui::Context;

fn fixture() -> (Timeline, ClipId) {
    let mut a = Annotation::text("Retained literal text");
    a.kind = AnnotationKind::Shape(ShapeKind::RoundedRectangle);
    a.size = [610.0, 240.0];
    a.style.fill = Some([20, 30, 40, 80]);
    a.style.stroke = Some(Stroke {
        color: [90, 100, 110, 200],
        width: 4.0,
        dashed: true,
    });
    a.style.corner_radius = 17.0;
    a.style.shadow = Some(Shadow::default());
    a.text.as_mut().unwrap().padding = -0.0;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Annotation(Box::new(a)),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained label".into());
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
        panic!("annotation fixture")
    };
    a
}
#[test]
fn annotation_geometry_changes_only_box_or_supported_radius_and_retains_paths_guards_noops() {
    let (original, id) = fixture();
    let mut actual = original.clone();
    let mut expected = original.clone();
    set_size(&mut actual, id, 64_125, 48_375).unwrap();
    annotation(&mut expected).size = [64.125, 48.375];
    assert_eq!(actual, expected);
    set_corner_radius(&mut actual, id, 12_500).unwrap();
    annotation(&mut expected).style.corner_radius = 12.5;
    assert_eq!(actual, expected);
    let bytes = serde_json::to_vec(&actual).unwrap();
    set_size(&mut actual, id, 64_125, 48_375).unwrap();
    set_corner_radius(&mut actual, id, 12_500).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    annotation(&mut actual).style.corner_radius = -0.0;
    let bytes = serde_json::to_vec(&actual).unwrap();
    set_corner_radius(&mut actual, id, 0).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    let mut line = Annotation::freehand(
        vec![[0.0, 0.2], [0.5, 0.8], [1.0, 0.3]],
        [120.0, 80.0],
        [255; 4],
        3.0,
    );
    line.sketch = Some(Sketch::new(Time::from_millis(800)));
    for a in [line, Annotation::effect(EffectKind::Blur)] {
        let mut actual = original.clone();
        actual.tracks[0].clips[0].source = ClipSource::Annotation(Box::new(a));
        let mut expected = actual.clone();
        set_size(&mut actual, id, 4_000, 16_384_000).unwrap();
        annotation(&mut expected).size = [4.0, 16384.0];
        assert_eq!(actual, expected);
        assert!(set_corner_radius(&mut actual, id, 0).is_err());
        assert_eq!(actual, expected);
    }
    let mut actual = original.clone();
    annotation(&mut actual).kind = AnnotationKind::AudioSpectrum;
    set_size(&mut actual, id, 8_000, 9_000).unwrap();
    assert_eq!(annotation(&mut actual).size, [8.0, 9.0]);
    annotation(&mut actual).kind = AnnotationKind::Shape(ShapeKind::SpeechBubble);
    set_corner_radius(&mut actual, id, 1_000_000).unwrap();
    assert_eq!(annotation(&mut actual).style.corner_radius, 1000.0);
    annotation(&mut actual).kind = AnnotationKind::Shape(ShapeKind::Rectangle);
    let before = actual.clone();
    assert!(set_corner_radius(&mut actual, id, 0).is_err());
    assert_eq!(actual, before);
    for size in [(3_999, 8_000), (8_000, 16_384_001)] {
        let mut bad = original.clone();
        assert!(set_size(&mut bad, id, size.0, size.1).is_err());
        assert_eq!(bad, original);
    }
    let mut bad = original.clone();
    assert!(set_corner_radius(&mut bad, id, 1_000_001).is_err());
    assert_eq!(bad, original);
    for reason in 0..4 {
        let mut bad = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => bad.tracks[1].clips[0].id = id,
            2 => bad.tracks[0].locked = true,
            3 => bad.tracks[0].clips[0].source = ClipSource::Color([255; 4]),
            _ => {}
        }
        let before = bad.clone();
        assert!(set_size(&mut bad, target, 610_000, 240_000).is_err());
        assert!(set_corner_radius(&mut bad, target, 17_000).is_err());
        assert_eq!(bad, before, "guard{reason}");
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
fn annotation_geometry_focused_mixed_batch_preserves_atomic_one_undo_noop_and_both_fixedpoint_guards()
 {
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
    let size = Edit::SetAnnotationSize {
        clip: U64(id.0),
        width_millipixels: U64(64_125),
        height_millipixels: U64(48_375),
    };
    let radius = Edit::SetAnnotationCornerRadius {
        clip: U64(id.0),
        radius_millipixels: U64(12_500),
    };
    let result = edits::apply(
        &mut app,
        &[size.clone(), radius.clone()],
        "Generated annotation geometry",
    )
    .unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![
            EditResult::SetAnnotationSize { clip: U64(id.0) },
            EditResult::SetAnnotationCornerRadius { clip: U64(id.0) }
        ]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    let a = annotation(expected.timeline.at_path_mut(&[group]).unwrap());
    a.size = [64.125, 48.375];
    a.style.corner_radius = 12.5;
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[size.clone(), radius.clone()], "Equal geometry")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::SetAnnotationCornerRadius {
                clip: U64(id.0),
                radius_millipixels: U64(0),
            },
            Edit::SetAnnotationSize {
                clip: U64(u64::MAX),
                width_millipixels: U64(8_000),
                height_millipixels: U64(9_000),
            },
        ],
        "Atomic refused geometry",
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
    for op in [size, radius] {
        assert_eq!(
            edits::apply(&mut app, &[op], "Refuse stale wrapper")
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
