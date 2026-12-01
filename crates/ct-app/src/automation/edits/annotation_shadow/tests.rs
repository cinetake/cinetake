//! Existing shadow-only mutation and normal scoped actor, no renderer/resource access.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{Clip, Group, Project, Time, annotation::EffectKind, sketch::Sketch};
use egui::Context;

fn fixture() -> (Timeline, ClipId) {
    let mut a = Annotation::text("Retained literal text");
    a.size = [310.0, 80.0];
    a.style.shadow = Some(Shadow::default());
    a.style.corner_radius = -0.0;
    a.text.as_mut().unwrap().padding = -0.0;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Annotation(Box::new(a)),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained annotation label".into());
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
fn annotation_shadow_only_slot_uses_ui_formula_preserves_equal_bits_and_refuses_ineligible_sources()
{
    let (original, id) = fixture();
    let mut actual = original.clone();
    let mut expected = original.clone();
    set(&mut actual, id, [10, 20, 30, 0], -12_500, 3_750).unwrap();
    annotation(&mut expected).style.shadow = Some(Shadow {
        color: [10, 20, 30, 0],
        offset: [-8.25, -12.5],
        blur: 3.75,
    });
    assert_eq!(actual, expected);
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(&mut actual, id, [10, 20, 30, 0], -12_500, 3_750).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    clear(&mut actual, id).unwrap();
    annotation(&mut expected).style.shadow = None;
    assert_eq!(actual, expected);
    clear(&mut actual, id).unwrap();
    assert_eq!(actual, expected);
    set(&mut actual, id, [1, 2, 3, 0], 0, 0).unwrap();
    annotation(&mut expected).style.shadow = Some(Shadow {
        color: [1, 2, 3, 0],
        offset: [0.0, 0.0],
        blur: 0.0,
    });
    assert_eq!(actual, expected);
    annotation(&mut actual).style.shadow = Some(Shadow {
        color: [1, 2, 3, 0],
        offset: [-0.0, -0.0],
        blur: -0.0,
    });
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(&mut actual, id, [1, 2, 3, 0], 0, 0).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    set(&mut actual, id, [4, 5, 6, 0], 0, 0).unwrap();
    let shadow = annotation(&mut actual).style.shadow.unwrap();
    assert_eq!(shadow.offset.map(f32::to_bits), [(-0.0_f32).to_bits(); 2]);
    assert_eq!(shadow.blur.to_bits(), (-0.0_f32).to_bits());
    for shadow in [
        Shadow {
            color: [1; 4],
            offset: [f32::NAN, 10.0],
            blur: f32::INFINITY,
        },
        Shadow {
            color: [2; 4],
            offset: [0.0, f32::NEG_INFINITY],
            blur: f32::NAN,
        },
    ] {
        let mut actual = original.clone();
        annotation(&mut actual).style.shadow = Some(shadow);
        let mut expected = original.clone();
        annotation(&mut expected).style.shadow = None;
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, expected);
    }
    let mut line = Annotation::freehand(vec![[0.0, 0.2], [1.0, 0.8]], [120.0, 80.0], [255; 4], 3.0);
    line.sketch = Some(Sketch::new(Time::from_millis(800)));
    let mut actual = original.clone();
    actual.tracks[0].clips[0].source = ClipSource::Annotation(Box::new(line));
    let mut expected = actual.clone();
    set(&mut actual, id, [0, 0, 255, 255], 10_000, 0).unwrap();
    annotation(&mut expected).style.shadow = Some(Shadow {
        color: [0, 0, 255, 255],
        offset: [f32::from_bits(0x40d3_3334), 10.0],
        blur: 0.0,
    });
    assert_eq!(actual, expected);
    for values in [(-200_001, 0), (200_001, 0), (0, 100_001)] {
        let mut bad = original.clone();
        assert!(set(&mut bad, id, [255; 4], values.0, values.1).is_err());
        assert_eq!(bad, original);
    }
    for reason in 0..6 {
        let mut bad = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => bad.tracks[1].clips[0].id = id,
            2 => bad.tracks[0].locked = true,
            3 => bad.tracks[0].clips[0].source = ClipSource::Color([255; 4]),
            4 => {
                bad.tracks[0].clips[0].source =
                    ClipSource::Annotation(Box::new(Annotation::effect(EffectKind::Blur)))
            }
            5 => annotation(&mut bad).kind = AnnotationKind::AudioSpectrum,
            _ => {}
        }
        let before = bad.clone();
        assert!(set(&mut bad, target, [0, 0, 0, 140], 6_000, 8_000).is_err());
        assert!(clear(&mut bad, target).is_err());
        assert_eq!(bad, before, "guard{reason}");
    }
}
fn op(id: ClipId) -> Edit {
    Edit::SetAnnotationShadow {
        clip: U64(id.0),
        color: [0, 0, 255, 255],
        distance_millipixels: I64(10_000),
        blur_millipixels: U64(0),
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
fn annotation_shadow_focused_actor_preserves_atomic_one_undo_noop_view_and_both_fixedpoint_guards()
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
    let result = edits::apply(&mut app, &[op(id)], "Generated annotation shadow").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::SetAnnotationShadow { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    annotation(expected.timeline.at_path_mut(&[group]).unwrap())
        .style
        .shadow = Some(Shadow {
        color: [0, 0, 255, 255],
        offset: [f32::from_bits(0x40d3_3334), 10.0],
        blur: 0.0,
    });
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal shadow")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::ClearAnnotationShadow { clip: U64(id.0) },
            op(ClipId(u64::MAX)),
        ],
        "Atomic refused shadow",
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
    for operation in [op(id), Edit::ClearAnnotationShadow { clip: U64(id.0) }] {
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
