//! Generated metadata, scoped transactions and no source/native/GPU work.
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
    effects::{ColorAdjust, LutFilter, Mask},
};
use egui::Context;

fn defaults() -> Parameters {
    Parameters {
        color: [0, 177, 64],
        tolerance_ppm: 250000,
        softness_ppm: 100000,
        despill_ppm: 500000,
    }
}
fn fixture() -> (Timeline, ClipId) {
    let package=CustomColorPackage::parse(br#"{"version":1,"profile":"clip-color-v1","name":"Generated retained effect","author":"Generated test","license":"Generated fixture only","expression":"rgb","parameters":[],"required_capabilities":["clip-color"]}"#).unwrap();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([40, 180, 70, 255]),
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
    // This metadata fixture never opens the literal LUT placeholder.
    clip.effects.lut = Some(LutFilter {
        path: "generated-unopened-retained-lut.cube".into(),
        strength: 0.25,
    });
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
fn chroma_set_clear_preserve_other_styles_keys_partners_and_strict_original_target_guards() {
    let (original, id) = fixture();
    for value in [
        defaults(),
        Parameters {
            color: [1, 2, 3],
            tolerance_ppm: 0,
            softness_ppm: 0,
            despill_ppm: 0,
        },
        Parameters {
            color: [255, 0, 255],
            tolerance_ppm: 1000000,
            softness_ppm: 1000000,
            despill_ppm: 1000000,
        },
    ] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].effects.chroma_key = Some(ChromaKey {
            color: value.color,
            tolerance: value.tolerance_ppm as f32 / 1_000_000.0,
            softness: value.softness_ppm as f32 / 1_000_000.0,
            despill: value.despill_ppm as f32 / 1_000_000.0,
        });
        set(&mut actual, id, value).unwrap();
        assert_eq!(actual, expected);
        set(&mut actual, id, value).unwrap();
        assert_eq!(actual, expected);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].effects.chroma_key = Some(ChromaKey {
        color: [1, 2, 3],
        tolerance: -0.0,
        softness: -0.0,
        despill: -0.0,
    });
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(
        &mut actual,
        id,
        Parameters {
            color: [1, 2, 3],
            tolerance_ppm: 0,
            softness_ppm: 0,
            despill_ppm: 0,
        },
    )
    .unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    actual.tracks[0].clips[0].effects.chroma_key = Some(ChromaKey {
        color: [1, 2, 3],
        tolerance: f32::NAN,
        softness: f32::INFINITY,
        despill: f32::NEG_INFINITY,
    });
    clear(&mut actual, id).unwrap();
    assert_eq!(actual, original);
    for bad in [
        Parameters {
            tolerance_ppm: 1000001,
            ..defaults()
        },
        Parameters {
            softness_ppm: 1000001,
            ..defaults()
        },
        Parameters {
            despill_ppm: u64::MAX,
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
        assert!(
            set(&mut actual, target, defaults()).is_err(),
            "set guard{reason}"
        );
        assert_eq!(actual, before);
        assert!(clear(&mut actual, target).is_err(), "clear guard{reason}");
        assert_eq!(actual, before);
    }
}

fn op(id: ClipId) -> Edit {
    Edit::SetClipChromaKey {
        clip: U64(id.0),
        color: [0, 255, 0],
        tolerance_ppm: U64(125000),
        softness_ppm: U64(250000),
        despill_ppm: U64(375000),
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
fn chroma_focused_batch_is_atomic_one_undo_noop_and_refuses_stale_root_wrappers() {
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
    let applied = edits::apply(&mut app, &[op(id)], "Generated chroma key").unwrap();
    assert!(applied.changed);
    assert_eq!(
        applied.operations,
        vec![EditResult::SetClipChromaKey { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .effects
        .chroma_key = Some(ChromaKey {
        color: [0, 255, 0],
        tolerance: 0.125,
        softness: 0.25,
        despill: 0.375,
    });
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal chroma key")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failure = edits::apply(
        &mut app,
        &[
            Edit::ClearClipChromaKey { clip: U64(id.0) },
            Edit::ClearClipChromaKey {
                clip: U64(u64::MAX),
            },
        ],
        "Atomic refused chroma key",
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
    app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        let wrapper = &mut p.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let stale = app.root_project().clone();
    let stale_history = history(&app);
    for edit in [op(id), Edit::ClearClipChromaKey { clip: U64(id.0) }] {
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
