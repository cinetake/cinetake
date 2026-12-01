//! Generated independent slots, real common scoped history, no native/GPU work.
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
    effects::{ChromaKey, ColorAdjust, Mask},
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
        brightness: 0.125,
        ..ColorAdjust::NEUTRAL
    });
    clip.effects.chroma_key = Some(ChromaKey::default());
    clip.effects.mask = Some(Mask::default());
    clip.effects.custom_color = Some(package.defaults());
    clip.effects.border = Some(Border::default());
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
fn picture_frame_independent_slots_preserve_other_state_zero_bits_and_original_guards() {
    let (original, id) = fixture();
    for radius in [0, 24125, 400000] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].effects.corners = Some(RoundedCorners {
            radius: radius as f32 / 1000.0,
        });
        set_corners(&mut actual, id, radius).unwrap();
        assert_eq!(actual, expected);
        set_corners(&mut actual, id, radius).unwrap();
        assert_eq!(actual, expected);
        clear_corners(&mut actual, id).unwrap();
        assert_eq!(actual, original);
        clear_corners(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    let mut border_base = original.clone();
    border_base.tracks[0].clips[0].effects.corners = Some(RoundedCorners { radius: 17.0 });
    border_base.tracks[0].clips[0].effects.border = None;
    for (color, width) in [
        ([1, 2, 3, 0], 0),
        ([10, 20, 30, 128], 8125),
        ([255; 4], 100000),
    ] {
        let mut actual = border_base.clone();
        let mut expected = border_base.clone();
        expected.tracks[0].clips[0].effects.border = Some(Border {
            color,
            width: width as f32 / 1000.0,
        });
        set_border(&mut actual, id, color, width).unwrap();
        assert_eq!(actual, expected);
        set_border(&mut actual, id, color, width).unwrap();
        assert_eq!(actual, expected);
        clear_border(&mut actual, id).unwrap();
        assert_eq!(actual, border_base);
        clear_border(&mut actual, id).unwrap();
        assert_eq!(actual, border_base);
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].effects.corners = Some(RoundedCorners { radius: -0.0 });
    actual.tracks[0].clips[0].effects.border = Some(Border {
        color: [1, 2, 3, 0],
        width: -0.0,
    });
    let bytes = serde_json::to_vec(&actual).unwrap();
    set_corners(&mut actual, id, 0).unwrap();
    set_border(&mut actual, id, [1, 2, 3, 0], 0).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    actual.tracks[0].clips[0].effects.corners = Some(RoundedCorners { radius: f32::NAN });
    clear_corners(&mut actual, id).unwrap();
    assert!(actual.tracks[0].clips[0].effects.corners.is_none());
    assert_eq!(
        actual.tracks[0].clips[0]
            .effects
            .border
            .unwrap()
            .width
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    actual.tracks[0].clips[0].effects.border = Some(Border {
        color: [1, 2, 3, 0],
        width: f32::INFINITY,
    });
    clear_border(&mut actual, id).unwrap();
    let mut cleared = original.clone();
    cleared.tracks[0].clips[0].effects.border = None;
    assert_eq!(actual, cleared);
    for value in [400001, u64::MAX] {
        let mut actual = original.clone();
        assert!(set_corners(&mut actual, id, value).is_err());
        assert_eq!(actual, original);
    }
    for value in [100001, u64::MAX] {
        let mut actual = original.clone();
        assert!(set_border(&mut actual, id, [1, 2, 3, 4], value).is_err());
        assert_eq!(actual, original);
    }
    for reason in 0..6 {
        let mut actual = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => actual.tracks[1].clips[0].id = id,
            2 => actual.tracks[0].locked = true,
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
        assert!(set_corners(&mut actual, target, 0).is_err());
        assert!(set_border(&mut actual, target, [255; 4], 0).is_err());
        assert!(clear_corners(&mut actual, target).is_err());
        assert!(clear_border(&mut actual, target).is_err());
        assert_eq!(actual, before, "all four guards{reason}");
    }
}

fn set_ops(id: ClipId) -> [Edit; 2] {
    [
        Edit::SetClipCorners {
            clip: U64(id.0),
            radius_millipixels: U64(12500),
        },
        Edit::SetClipBorder {
            clip: U64(id.0),
            color: [10, 20, 30, 128],
            width_millipixels: U64(3750),
        },
    ]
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
fn picture_frame_focused_batch_has_one_undo_atomic_rollback_noop_and_four_fixedpoint_guards() {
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
    let result = edits::apply(&mut app, &set_ops(id), "Generated picture frame").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![
            EditResult::SetClipCorners { clip: U64(id.0) },
            EditResult::SetClipBorder { clip: U64(id.0) }
        ]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    let effects = &mut expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0].effects;
    effects.corners = Some(RoundedCorners { radius: 12.5 });
    effects.border = Some(Border {
        color: [10, 20, 30, 128],
        width: 3.75,
    });
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &set_ops(id), "Equal picture frame")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::ClearClipCorners { clip: U64(id.0) },
            Edit::ClearClipBorder {
                clip: U64(u64::MAX),
            },
        ],
        "Atomic refused frame",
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
    let [corners, border] = set_ops(id);
    for edit in [
        corners,
        border,
        Edit::ClearClipCorners { clip: U64(id.0) },
        Edit::ClearClipBorder { clip: U64(id.0) },
    ] {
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
