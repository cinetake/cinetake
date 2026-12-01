//! Generated annotation metadata and the normal scoped actor, no source/resource access.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Clip, Group, Project, Time,
    annotation::{EffectKind, Shadow},
    sketch::Sketch,
};
use egui::Context;

fn fixture() -> (Timeline, ClipId) {
    let mut a = Annotation::text("Retained literal text");
    a.size = [610.0, 240.0];
    a.style.fill = Some([20, 30, 40, 80]);
    a.style.stroke = Some(Stroke {
        color: [90, 100, 110, 200],
        width: 4.0,
        dashed: false,
    });
    a.style.corner_radius = 17.0;
    a.style.shadow = Some(Shadow::default());
    a.text.as_mut().unwrap().padding = -0.0;
    a.text.as_mut().unwrap().line_height = 1.75;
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
fn annotation_paint_slot_only_none_alpha_zero_freehand_and_guard_contracts() {
    let (original, id) = fixture();
    let mut actual = original.clone();
    let mut expected = original.clone();
    for fill in [
        CaptionBackground::None,
        CaptionBackground::Rgba([10, 20, 30, 0]),
    ] {
        set_fill(&mut actual, id, fill).unwrap();
        annotation(&mut expected).style.fill = match fill {
            CaptionBackground::None => None,
            CaptionBackground::Rgba(c) => Some(c),
        };
        assert_eq!(actual, expected);
        let bytes = serde_json::to_vec(&actual).unwrap();
        set_fill(&mut actual, id, fill).unwrap();
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    }
    set_stroke(&mut actual, id, [1, 2, 3, 0], 1_250, true).unwrap();
    annotation(&mut expected).style.stroke = Some(Stroke {
        color: [1, 2, 3, 0],
        width: 1.25,
        dashed: true,
    });
    assert_eq!(actual, expected);
    let bytes = serde_json::to_vec(&actual).unwrap();
    set_stroke(&mut actual, id, [1, 2, 3, 0], 1_250, true).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    assert_eq!(
        annotation(&mut actual)
            .text
            .as_ref()
            .unwrap()
            .padding
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    for width in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        annotation(&mut actual).style.stroke.as_mut().unwrap().width = width;
        clear_stroke(&mut actual, id).unwrap();
        annotation(&mut expected).style.stroke = None;
        assert_eq!(actual, expected);
        clear_stroke(&mut actual, id).unwrap();
        assert_eq!(actual, expected);
        annotation(&mut actual).style.stroke = Some(Stroke {
            color: [1, 2, 3, 0],
            width: 1.25,
            dashed: true,
        });
    }
    for width in [499, 100_001, u64::MAX] {
        let mut bad = original.clone();
        assert!(set_stroke(&mut bad, id, [255; 4], width, false).is_err());
        assert_eq!(bad, original);
    }
    let mut line = Annotation::freehand(
        vec![[0.0, 0.2], [0.5, 0.8], [1.0, 0.3]],
        [120.0, 80.0],
        [255; 4],
        3.0,
    );
    line.sketch = Some(Sketch::new(Time::from_millis(800)));
    let mut actual = original.clone();
    actual.tracks[0].clips[0].source = ClipSource::Annotation(Box::new(line));
    let mut expected = actual.clone();
    assert!(set_fill(&mut actual, id, CaptionBackground::None).is_err());
    assert_eq!(actual, expected);
    set_stroke(&mut actual, id, [70, 80, 90, 100], 500, true).unwrap();
    annotation(&mut expected).style.stroke = Some(Stroke {
        color: [70, 80, 90, 100],
        width: 0.5,
        dashed: true,
    });
    assert_eq!(actual, expected);
    clear_stroke(&mut actual, id).unwrap();
    annotation(&mut expected).style.stroke = None;
    assert_eq!(actual, expected);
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
        assert!(set_fill(&mut bad, target, CaptionBackground::Rgba([20, 30, 40, 80])).is_err());
        assert!(set_stroke(&mut bad, target, [90, 100, 110, 200], 4_000, false).is_err());
        assert!(clear_stroke(&mut bad, target).is_err());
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
fn annotation_paint_scoped_batch_is_one_undo_atomic_noop_and_all_three_fixedpoint_guards() {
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
    let fill = Edit::SetAnnotationFill {
        clip: U64(id.0),
        fill: CaptionBackground::None,
    };
    let stroke = Edit::SetAnnotationStroke {
        clip: U64(id.0),
        color: [7, 8, 9, 255],
        width_millipixels: U64(2_000),
        dashed: true,
    };
    let result = edits::apply(
        &mut app,
        &[fill.clone(), stroke.clone()],
        "Generated annotation paint",
    )
    .unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![
            EditResult::SetAnnotationFill { clip: U64(id.0) },
            EditResult::SetAnnotationStroke { clip: U64(id.0) }
        ]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    let a = annotation(expected.timeline.at_path_mut(&[group]).unwrap());
    a.style.fill = None;
    a.style.stroke = Some(Stroke {
        color: [7, 8, 9, 255],
        width: 2.0,
        dashed: true,
    });
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[fill.clone(), stroke.clone()], "Equal paint")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::ClearAnnotationStroke { clip: U64(id.0) },
            Edit::SetAnnotationFill {
                clip: U64(u64::MAX),
                fill: CaptionBackground::None,
            },
        ],
        "Atomic refused paint",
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
    for op in [
        fill,
        stroke,
        Edit::ClearAnnotationStroke { clip: U64(id.0) },
    ] {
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
