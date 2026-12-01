//! Generated picture metadata, actual scoped transactions and no native/GPU work.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    ClipSource, Group, MediaId, Project, Time, custom_color::CustomColorPackage, effects::Border,
};
use egui::Context;

fn neutral() -> Parameters {
    Parameters {
        brightness_milli: 0,
        contrast_milli: 0,
        saturation_milli: 0,
        temperature_milli: 0,
        gamma_milli: 1000,
    }
}
fn fixture() -> (Timeline, ClipId) {
    let package=CustomColorPackage::parse(br#"{"version":1,"profile":"clip-color-v1","name":"Generated retained effect","author":"Generated test","license":"Generated fixture only","expression":"rgb","parameters":[],"required_capabilities":["clip-color"]}"#).unwrap();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([200, 80, 40, 255]),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained picture metadata".into());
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
fn built_in_color_set_clear_preserve_all_other_state_and_refuse_bounds_identity_locks() {
    let (original, id) = fixture();
    let values = [
        neutral(),
        Parameters {
            brightness_milli: -1000,
            contrast_milli: 1000,
            saturation_milli: -1000,
            temperature_milli: 1000,
            gamma_milli: 200,
        },
        Parameters {
            brightness_milli: 125,
            contrast_milli: -250,
            saturation_milli: 375,
            temperature_milli: -500,
            gamma_milli: 3000,
        },
    ];
    for value in values {
        let mut actual = original.clone();
        let mut expected = original.clone();
        let at = expected.find(id).unwrap();
        expected.tracks[at.track].clips[at.index].effects.color = Some(ColorAdjust {
            brightness: value.brightness_milli as f32 / 1000.0,
            contrast: value.contrast_milli as f32 / 1000.0,
            saturation: value.saturation_milli as f32 / 1000.0,
            temperature: value.temperature_milli as f32 / 1000.0,
            gamma: value.gamma_milli as f32 / 1000.0,
        });
        set(&mut actual, id, value).unwrap();
        assert_eq!(
            actual, expected,
            "only the exact target color slot changes, not its linked partner"
        );
        set(&mut actual, id, value).unwrap();
        assert_eq!(actual, expected);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].effects.color = Some(ColorAdjust {
        brightness: -0.0,
        contrast: -0.0,
        saturation: -0.0,
        temperature: -0.0,
        gamma: 1.0,
    });
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(&mut actual, id, neutral()).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    actual.tracks[0].clips[0].effects.color = Some(ColorAdjust {
        brightness: f32::NAN,
        gamma: f32::INFINITY,
        ..ColorAdjust::NEUTRAL
    });
    clear(&mut actual, id).unwrap();
    assert_eq!(actual, original);
    for bad in [
        Parameters {
            brightness_milli: -1001,
            ..neutral()
        },
        Parameters {
            contrast_milli: 1001,
            ..neutral()
        },
        Parameters {
            saturation_milli: i64::MIN,
            ..neutral()
        },
        Parameters {
            temperature_milli: i64::MAX,
            ..neutral()
        },
        Parameters {
            gamma_milli: 199,
            ..neutral()
        },
        Parameters {
            gamma_milli: 3001,
            ..neutral()
        },
    ] {
        let mut actual = original.clone();
        assert!(set(&mut actual, id, bad).is_err());
        assert_eq!(actual, original);
    }
    for reason in 0..4 {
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
            _ => {}
        }
        let before = actual.clone();
        assert!(set(&mut actual, target, neutral()).is_err());
        assert_eq!(actual, before);
        assert!(clear(&mut actual, target).is_err());
        assert_eq!(actual, before);
    }
}

fn op(id: ClipId) -> Edit {
    Edit::SetClipColorAdjust {
        clip: U64(id.0),
        brightness_milli: I64(125),
        contrast_milli: I64(-250),
        saturation_milli: I64(375),
        temperature_milli: I64(-500),
        gamma_milli: U64(1500),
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
fn built_in_color_focused_batch_is_atomic_one_undo_noop_and_preserves_root_wrapper_fixedpoint() {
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
    let applied = edits::apply(&mut app, &[op(id)], "Generated color adjust").unwrap();
    assert!(applied.changed);
    assert_eq!(
        applied.operations,
        vec![EditResult::SetClipColorAdjust { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .effects
        .color = Some(ColorAdjust {
        brightness: 0.125,
        contrast: -0.25,
        saturation: 0.375,
        temperature: -0.5,
        gamma: 1.5,
    });
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal color adjust")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failure = edits::apply(
        &mut app,
        &[
            Edit::ClearClipColorAdjust { clip: U64(id.0) },
            Edit::ClearClipColorAdjust {
                clip: U64(u64::MAX),
            },
        ],
        "Atomic refused color adjust",
    )
    .err()
    .unwrap();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &changed);
    assert_eq!(history(&app), changed_history);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), before.1);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &changed);
    app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        let wrapper = &mut project.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let stale = app.root_project().clone();
    let stale_history = history(&app);
    for edit in [op(id), Edit::ClearClipColorAdjust { clip: U64(id.0) }] {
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

#[test]
fn sources_without_visual_style_paths_refuse_color_edits_and_keep_saved_values() {
    let (base, id) = fixture();
    for source in [
        ClipSource::Annotation(Box::new(ct_model::annotation::Annotation::text(
            "Own annotation style",
        ))),
        ClipSource::Background(ct_model::background::Background::default()),
    ] {
        let mut timeline = base.clone();
        timeline.tracks[0].clips[0].source = source;
        timeline.tracks[0].clips[0].effects.color = Some(ColorAdjust::NEUTRAL);
        let before = timeline.clone();
        assert!(set(&mut timeline, id, neutral()).is_err());
        assert_eq!(timeline, before);
        assert!(clear(&mut timeline, id).is_err());
        assert_eq!(timeline, before);
    }
}
