//! Canonical-only progress admission and the existing scoped actor, no rendering/resources.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Clip, Group, Project,
    annotation::{EffectKind, Shadow, TextBlock},
};
use egui::Context;

fn fixture() -> (Timeline, ClipId) {
    let mut a = Annotation::arrow([20, 30, 40, 200]);
    a.size = [310.0, 80.0];
    a.style.fill = Some([7, 8, 9, 100]);
    a.style.shadow = Some(Shadow::default());
    a.style.corner_radius = -0.0;
    a.text = Some(TextBlock {
        text: "Retained literal text".into(),
        ..Default::default()
    });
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
        panic!("annotation fixture")
    };
    a
}
#[test]
fn sketch_canonical_authoring_only_changes_progress_slot_and_preserves_exact_same_duration_noop() {
    let (original, id) = fixture();
    for ellipse in [false, true] {
        let mut actual = original.clone();
        if ellipse {
            annotation(&mut actual).kind = AnnotationKind::Shape(ShapeKind::Ellipse);
        }
        let mut expected = actual.clone();
        for duration in [Time::from_millis(50), Time::from_millis(60_000)] {
            set(&mut actual, id, duration.ticks()).unwrap();
            annotation(&mut expected).sketch = Some(Sketch::new(duration));
            assert_eq!(actual, expected);
            let bytes = serde_json::to_vec(&actual).unwrap();
            set(&mut actual, id, duration.ticks()).unwrap();
            assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
        }
        clear(&mut actual, id).unwrap();
        annotation(&mut expected).sketch = None;
        assert_eq!(actual, expected);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, expected);
    }
    // Any positive exactly canonical old end is recognized without subtracting clocks.
    for old in [Time::from_millis(1), Time(i64::MAX)] {
        let mut actual = original.clone();
        annotation(&mut actual).sketch = Some(Sketch::new(old));
        assert_eq!(
            canonical_duration(annotation(&mut actual).sketch.as_ref().unwrap()),
            Some(old)
        );
        set(&mut actual, id, Time::from_millis(500).ticks()).unwrap();
        let mut expected = original.clone();
        annotation(&mut expected).sketch = Some(Sketch::new(Time::from_millis(500)));
        assert_eq!(actual, expected);
    }
}
#[test]
fn sketch_custom_progress_set_refuses_clear_recovers_and_source_lock_duration_guards_hold() {
    let (original, id) = fixture();
    for reason in 0..4 {
        let mut custom = Sketch::new(Time::from_millis(1000));
        match reason {
            0 => {
                custom.progress.keyframes.clear();
                custom.progress.value = 0.4;
            }
            1 => {
                custom.progress.keyframes[0].time = Time(7);
                custom.progress.keyframes[1].time = Time::from_millis(1000) + Time(7);
            }
            2 => custom.progress.keyframes.push(custom.progress.keyframes[1]),
            3 => custom.progress.keyframes[0].value = -0.0,
            _ => {}
        }
        let mut actual = original.clone();
        annotation(&mut actual).sketch = Some(custom);
        let before = actual.clone();
        assert!(set(&mut actual, id, Time::from_millis(1000).ticks()).is_err());
        assert_eq!(actual, before, "custom{reason}");
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    for duration in [
        Time::from_millis(50).ticks() - 1,
        Time::from_millis(60_000).ticks() + 1,
        i64::MIN,
    ] {
        let mut bad = original.clone();
        assert!(set(&mut bad, id, duration).is_err());
        assert_eq!(bad, original);
    }
    for reason in 0..7 {
        let mut bad = original.clone();
        annotation(&mut bad).sketch = Some(Sketch::new(Time::from_millis(1000)));
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => bad.tracks[1].clips[0].id = id,
            2 => bad.tracks[0].locked = true,
            3 => bad.tracks[0].clips[0].source = ClipSource::Color([255; 4]),
            4 => annotation(&mut bad).kind = AnnotationKind::Shape(ShapeKind::RoundedRectangle),
            5 => {
                bad.tracks[0].clips[0].source =
                    ClipSource::Annotation(Box::new(Annotation::effect(EffectKind::Blur)))
            }
            6 => {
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
        assert!(set(&mut bad, target, Time::from_millis(1000).ticks()).is_err());
        assert!(clear(&mut bad, target).is_err());
        assert_eq!(bad, before, "guard{reason}");
    }
}
fn op(id: ClipId) -> Edit {
    Edit::SetAnnotationSketch {
        clip: U64(id.0),
        duration: I64(Time::from_millis(200).ticks()),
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
fn sketch_scoped_actor_preserves_atomic_one_undo_noop_view_and_both_fixedpoint_guards() {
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
    let result = edits::apply(&mut app, &[op(id)], "Generated canonical sketch").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::SetAnnotationSketch { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    annotation(expected.timeline.at_path_mut(&[group]).unwrap()).sketch =
        Some(Sketch::new(Time::from_millis(200)));
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal canonical sketch")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::ClearAnnotationSketch { clip: U64(id.0) },
            op(ClipId(u64::MAX)),
        ],
        "Atomic refused sketch",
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
    for operation in [op(id), Edit::ClearAnnotationSketch { clip: U64(id.0) }] {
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
