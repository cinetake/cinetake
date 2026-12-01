//! Generated whole-slot metadata and normal scoped history, no native/GPU work.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Annotation, ClipSource, Group, MediaId, Project, Time,
    annotation::ShapeKind,
    background::Background,
    custom_color::CustomColorPackage,
    effects::{Border, ColorAdjust, DeviceFrame, DropShadow, Glow},
};
use egui::Context;

fn defaults() -> Parameters {
    Parameters {
        shape: ClipMaskShape::Rectangle,
        left_ppm: 100000,
        top_ppm: 100000,
        width_ppm: 800000,
        height_ppm: 800000,
        radius_millipixels: 0,
        feather_millipixels: 0,
        invert: false,
    }
}
fn fixture() -> (Timeline, ClipId) {
    let package=CustomColorPackage::parse(br#"{"version":1,"profile":"clip-color-v1","name":"Generated retained effect","author":"Generated test","license":"Generated fixture only","expression":"rgb","parameters":[],"required_capabilities":["clip-color"]}"#).unwrap();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([80, 120, 180, 255]),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained styled picture".into());
    clip.effects.color = Some(ColorAdjust {
        brightness: -0.0,
        ..ColorAdjust::NEUTRAL
    });
    clip.effects.custom_color = Some(package.defaults());
    clip.effects.border = Some(Border::default());
    clip.effects.shadow = Some(DropShadow::default());
    clip.effects.glow = Some(Glow::default());
    clip.effects.device_frame = Some(DeviceFrame::default());
    clip.transform
        .position
        .set_at(Time::from_millis(77), [4.0, 8.0], true);
    clip.audio.volume.set_at(Time::from_millis(90), 0.5, true);
    let mut timeline = Timeline::with_tracks(2);
    let first = timeline.insert_clip(0, clip.clone()).unwrap();
    let second = timeline.insert_clip(1, clip).unwrap();
    timeline.link_clips(&[first, second]).unwrap();
    timeline.captions.add(
        Time::ZERO,
        Time::from_millis(1000),
        "Retained caption".into(),
    );
    timeline.add_marker(Time::from_millis(500), "Retained marker");
    (timeline, first)
}

#[test]
fn mask_whole_slot_keeps_ellipse_radius_other_state_zero_bits_and_original_guards() {
    let (original, id) = fixture();
    for value in [
        defaults(),
        Parameters {
            shape: ClipMaskShape::Ellipse,
            left_ppm: -1000000,
            top_ppm: 2000000,
            width_ppm: 3000000,
            height_ppm: 10000,
            radius_millipixels: 400000,
            feather_millipixels: 200000,
            invert: true,
        },
        Parameters {
            shape: ClipMaskShape::Ellipse,
            left_ppm: 125000,
            top_ppm: 250000,
            width_ppm: 500000,
            height_ppm: 375000,
            radius_millipixels: 12000,
            feather_millipixels: 6250,
            invert: false,
        },
    ] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].effects.mask = Some(Mask {
            shape: match value.shape {
                ClipMaskShape::Rectangle => MaskShape::Rectangle,
                ClipMaskShape::Ellipse => MaskShape::Ellipse,
            },
            rect: [
                value.left_ppm as f32 / 1_000_000.0,
                value.top_ppm as f32 / 1_000_000.0,
                value.width_ppm as f32 / 1_000_000.0,
                value.height_ppm as f32 / 1_000_000.0,
            ],
            radius: value.radius_millipixels as f32 / 1000.0,
            feather: value.feather_millipixels as f32 / 1000.0,
            invert: value.invert,
        });
        set(&mut actual, id, value).unwrap();
        assert_eq!(actual, expected);
        let bytes = serde_json::to_vec(&actual).unwrap();
        set(&mut actual, id, value).unwrap();
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].effects.mask = Some(Mask {
        shape: MaskShape::Ellipse,
        rect: [-0.0, -0.0, 0.5, 0.5],
        radius: -0.0,
        feather: -0.0,
        invert: true,
    });
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(
        &mut actual,
        id,
        Parameters {
            shape: ClipMaskShape::Ellipse,
            left_ppm: 0,
            top_ppm: 0,
            width_ppm: 500000,
            height_ppm: 500000,
            radius_millipixels: 0,
            feather_millipixels: 0,
            invert: true,
        },
    )
    .unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    actual.tracks[0].clips[0].effects.mask = Some(Mask {
        rect: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0],
        radius: f32::NAN,
        feather: f32::INFINITY,
        ..Mask::default()
    });
    clear(&mut actual, id).unwrap();
    assert_eq!(actual, original);
    for bad in [
        Parameters {
            left_ppm: -1000001,
            ..defaults()
        },
        Parameters {
            top_ppm: 2000001,
            ..defaults()
        },
        Parameters {
            width_ppm: 9999,
            ..defaults()
        },
        Parameters {
            height_ppm: 3000001,
            ..defaults()
        },
        Parameters {
            radius_millipixels: 400001,
            ..defaults()
        },
        Parameters {
            feather_millipixels: 200001,
            ..defaults()
        },
    ] {
        let mut actual = original.clone();
        assert!(set(&mut actual, id, bad).is_err());
        assert_eq!(actual, original);
    }
    for reason in 0..6 {
        let mut actual = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => actual.tracks[1].clips[0].id = id,
            2 => {
                actual.tracks[0].clips[0].effects.mask = Some(Mask::default());
                actual.tracks[0].locked = true;
            }
            3 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(7),
                    video_stream: None,
                    audio_stream: Some(3),
                }
            }
            4 => {
                actual.tracks[0].clips[0].source = ClipSource::Annotation(Box::new(
                    Annotation::shape(ShapeKind::Rectangle, [255; 4]),
                ))
            }
            5 => actual.tracks[0].clips[0].source = ClipSource::Background(Background::default()),
            _ => {}
        }
        let before = actual.clone();
        assert!(set(&mut actual, target, defaults()).is_err());
        assert!(clear(&mut actual, target).is_err());
        assert_eq!(actual, before, "set/clear guard{reason}");
    }
}

fn op(id: ClipId) -> Edit {
    Edit::SetClipMask {
        clip: U64(id.0),
        shape: ClipMaskShape::Ellipse,
        left_ppm: I64(125000),
        top_ppm: I64(250000),
        width_ppm: U64(500000),
        height_ppm: U64(375000),
        radius_millipixels: U64(12000),
        feather_millipixels: U64(6250),
        invert: true,
    }
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

#[test]
fn mask_focused_batch_retains_one_undo_rollback_noop_and_both_fixedpoint_guards() {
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
    let result = edits::apply(&mut app, &[op(id)], "Generated whole mask").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::SetClipMask { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .effects
        .mask = Some(Mask {
        shape: MaskShape::Ellipse,
        rect: [0.125, 0.25, 0.5, 0.375],
        radius: 12.0,
        feather: 6.25,
        invert: true,
    });
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal whole mask")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::ClearClipMask { clip: U64(id.0) },
            Edit::ClearClipMask {
                clip: U64(u64::MAX),
            },
        ],
        "Atomic refused mask",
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
        let wrapper = &mut p.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let stale = app.root_project().clone();
    let stale_history = history(&app);
    for edit in [op(id), Edit::ClearClipMask { clip: U64(id.0) }] {
        assert_eq!(
            edits::apply(&mut app, &[edit], "Refuse stale wrappers")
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
