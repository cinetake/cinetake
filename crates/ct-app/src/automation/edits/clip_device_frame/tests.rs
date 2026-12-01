//! Generated metadata and normal scoped history; no native/GPU/hardware work.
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
    effects::{Border, ColorAdjust, DropShadow, Glow, Mask, RoundedCorners},
};
use egui::Context;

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
    clip.effects.mask = Some(Mask::default());
    clip.effects.custom_color = Some(package.defaults());
    clip.effects.corners = Some(RoundedCorners::default());
    clip.effects.border = Some(Border::default());
    clip.effects.shadow = Some(DropShadow::default());
    clip.effects.glow = Some(Glow::default());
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
fn device_frame_maps_all_kinds_preserves_other_state_and_original_admission_guards() {
    let (original, id) = fixture();
    for (kind, model, light) in [
        (ClipDeviceKind::Laptop, DeviceKind::Laptop, false),
        (ClipDeviceKind::Monitor, DeviceKind::Monitor, true),
        (ClipDeviceKind::Phone, DeviceKind::Phone, false),
        (ClipDeviceKind::Tablet, DeviceKind::Tablet, true),
        (ClipDeviceKind::Browser, DeviceKind::Browser, false),
    ] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].effects.device_frame = Some(DeviceFrame { kind: model, light });
        set(&mut actual, id, kind, light).unwrap();
        assert_eq!(actual, expected);
        let bytes = serde_json::to_vec(&actual).unwrap();
        set(&mut actual, id, kind, light).unwrap();
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    for reason in 0..6 {
        let mut actual = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => actual.tracks[1].clips[0].id = id,
            2 => {
                actual.tracks[0].clips[0].effects.device_frame = Some(DeviceFrame {
                    kind: DeviceKind::Laptop,
                    light: false,
                });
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
        assert!(set(&mut actual, target, ClipDeviceKind::Laptop, false).is_err());
        assert!(clear(&mut actual, target).is_err());
        assert_eq!(actual, before, "set/clear guard{reason}");
    }
}

fn op(id: ClipId) -> Edit {
    Edit::SetClipDeviceFrame {
        clip: U64(id.0),
        kind: ClipDeviceKind::Browser,
        light: true,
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
fn device_frame_focused_batch_retains_one_undo_rollback_noop_and_both_fixedpoint_guards() {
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
    let result = edits::apply(&mut app, &[op(id)], "Generated device frame").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::SetClipDeviceFrame { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .effects
        .device_frame = Some(DeviceFrame {
        kind: DeviceKind::Browser,
        light: true,
    });
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal device frame")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::ClearClipDeviceFrame { clip: U64(id.0) },
            Edit::ClearClipDeviceFrame {
                clip: U64(u64::MAX),
            },
        ],
        "Atomic refused device frame",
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
    for edit in [op(id), Edit::ClearClipDeviceFrame { clip: U64(id.0) }] {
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
