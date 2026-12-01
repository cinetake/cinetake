//! Generated metadata and normal scoped transactions; no render/native work.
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
    effects::{Border, ColorAdjust, Mask, RoundedCorners},
};
use egui::Context;

fn shadow() -> ShadowParameters {
    ShadowParameters {
        color: [10, 20, 30, 128],
        offset_x_millipixels: -12500,
        offset_y_millipixels: 16250,
        blur_millipixels: 28750,
    }
}
fn glow() -> GlowParameters {
    GlowParameters {
        color: [50, 100, 150, 192],
        radius_millipixels: 32750,
        intensity_ppm: 1250000,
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
        brightness: 0.125,
        ..ColorAdjust::NEUTRAL
    });
    clip.effects.mask = Some(Mask::default());
    clip.effects.custom_color = Some(package.defaults());
    clip.effects.corners = Some(RoundedCorners::default());
    clip.effects.border = Some(Border::default());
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
fn shadow_glow_independent_slots_preserve_other_state_zero_bits_and_original_guards() {
    let (original, id) = fixture();
    for value in [
        shadow(),
        ShadowParameters {
            color: [1, 2, 3, 0],
            offset_x_millipixels: 0,
            offset_y_millipixels: 0,
            blur_millipixels: 0,
        },
        ShadowParameters {
            offset_x_millipixels: -400000,
            offset_y_millipixels: 400000,
            blur_millipixels: 150000,
            ..shadow()
        },
    ] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].effects.shadow = Some(DropShadow {
            color: value.color,
            offset: [
                value.offset_x_millipixels as f32 / 1000.0,
                value.offset_y_millipixels as f32 / 1000.0,
            ],
            blur: value.blur_millipixels as f32 / 1000.0,
        });
        set_shadow(&mut actual, id, value).unwrap();
        assert_eq!(actual, expected);
        set_shadow(&mut actual, id, value).unwrap();
        assert_eq!(actual, expected);
        clear_shadow(&mut actual, id).unwrap();
        assert_eq!(actual, original);
        clear_shadow(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    let mut glow_base = original.clone();
    glow_base.tracks[0].clips[0].effects.shadow = Some(DropShadow::default());
    glow_base.tracks[0].clips[0].effects.glow = None;
    for value in [
        glow(),
        GlowParameters {
            color: [1, 2, 3, 0],
            radius_millipixels: 0,
            intensity_ppm: 0,
        },
        GlowParameters {
            radius_millipixels: 150000,
            intensity_ppm: 2000000,
            ..glow()
        },
    ] {
        let mut actual = glow_base.clone();
        let mut expected = glow_base.clone();
        expected.tracks[0].clips[0].effects.glow = Some(Glow {
            color: value.color,
            radius: value.radius_millipixels as f32 / 1000.0,
            intensity: value.intensity_ppm as f32 / 1_000_000.0,
        });
        set_glow(&mut actual, id, value).unwrap();
        assert_eq!(actual, expected);
        set_glow(&mut actual, id, value).unwrap();
        assert_eq!(actual, expected);
        clear_glow(&mut actual, id).unwrap();
        assert_eq!(actual, glow_base);
        clear_glow(&mut actual, id).unwrap();
        assert_eq!(actual, glow_base);
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].effects.shadow = Some(DropShadow {
        color: [1, 2, 3, 0],
        offset: [-0.0, -0.0],
        blur: -0.0,
    });
    actual.tracks[0].clips[0].effects.glow = Some(Glow {
        color: [4, 5, 6, 0],
        radius: -0.0,
        intensity: -0.0,
    });
    let bytes = serde_json::to_vec(&actual).unwrap();
    set_shadow(
        &mut actual,
        id,
        ShadowParameters {
            color: [1, 2, 3, 0],
            offset_x_millipixels: 0,
            offset_y_millipixels: 0,
            blur_millipixels: 0,
        },
    )
    .unwrap();
    set_glow(
        &mut actual,
        id,
        GlowParameters {
            color: [4, 5, 6, 0],
            radius_millipixels: 0,
            intensity_ppm: 0,
        },
    )
    .unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    actual.tracks[0].clips[0].effects.shadow = Some(DropShadow {
        color: [1, 2, 3, 0],
        offset: [f32::NAN, f32::INFINITY],
        blur: f32::NEG_INFINITY,
    });
    clear_shadow(&mut actual, id).unwrap();
    assert!(actual.tracks[0].clips[0].effects.shadow.is_none());
    assert_eq!(
        actual.tracks[0].clips[0]
            .effects
            .glow
            .unwrap()
            .radius
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    actual.tracks[0].clips[0].effects.glow = Some(Glow {
        color: [4, 5, 6, 0],
        radius: f32::NAN,
        intensity: f32::INFINITY,
    });
    clear_glow(&mut actual, id).unwrap();
    let mut cleared = original.clone();
    cleared.tracks[0].clips[0].effects.glow = None;
    assert_eq!(actual, cleared);
    for bad in [
        ShadowParameters {
            offset_x_millipixels: -400001,
            ..shadow()
        },
        ShadowParameters {
            offset_y_millipixels: 400001,
            ..shadow()
        },
        ShadowParameters {
            blur_millipixels: 150001,
            ..shadow()
        },
    ] {
        let mut actual = original.clone();
        assert!(set_shadow(&mut actual, id, bad).is_err());
        assert_eq!(actual, original);
    }
    for bad in [
        GlowParameters {
            radius_millipixels: 150001,
            ..glow()
        },
        GlowParameters {
            intensity_ppm: 2000001,
            ..glow()
        },
    ] {
        let mut actual = original.clone();
        assert!(set_glow(&mut actual, id, bad).is_err());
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
        assert!(set_shadow(&mut actual, target, shadow()).is_err());
        assert!(set_glow(&mut actual, target, glow()).is_err());
        assert!(clear_shadow(&mut actual, target).is_err());
        assert!(clear_glow(&mut actual, target).is_err());
        assert_eq!(actual, before, "all4 target guards{reason}");
    }
}

fn set_ops(id: ClipId) -> [Edit; 2] {
    [
        Edit::SetClipShadow {
            clip: U64(id.0),
            color: [10, 20, 30, 128],
            offset_x_millipixels: I64(-12500),
            offset_y_millipixels: I64(16250),
            blur_millipixels: U64(28750),
        },
        Edit::SetClipGlow {
            clip: U64(id.0),
            color: [50, 100, 150, 192],
            radius_millipixels: U64(32750),
            intensity_ppm: U64(1250000),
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
fn shadow_glow_focused_batch_is_one_undo_atomic_noop_and_preserves_all_fixedpoint_guards() {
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
    let result = edits::apply(&mut app, &set_ops(id), "Generated shadow/glow").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![
            EditResult::SetClipShadow { clip: U64(id.0) },
            EditResult::SetClipGlow { clip: U64(id.0) }
        ]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    let effects = &mut expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0].effects;
    effects.shadow = Some(DropShadow {
        color: [10, 20, 30, 128],
        offset: [-12.5, 16.25],
        blur: 28.75,
    });
    effects.glow = Some(Glow {
        color: [50, 100, 150, 192],
        radius: 32.75,
        intensity: 1.25,
    });
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &set_ops(id), "Equal shadow/glow")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::ClearClipShadow { clip: U64(id.0) },
            Edit::ClearClipGlow {
                clip: U64(u64::MAX),
            },
        ],
        "Atomic refused shadow/glow",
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
    let [shadow, glow] = set_ops(id);
    for edit in [
        shadow,
        glow,
        Edit::ClearClipShadow { clip: U64(id.0) },
        Edit::ClearClipGlow { clip: U64(id.0) },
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
