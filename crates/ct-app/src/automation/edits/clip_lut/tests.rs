//! Saved metadata and common scoped history only; no LUT file is created or opened.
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
    effects::{Border, ColorAdjust, LutFilter},
};
use egui::Context;
use std::path::PathBuf;

fn fixture() -> (Timeline, ClipId) {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([80, 120, 180, 255]),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained picture".into());
    clip.effects.lut = Some(LutFilter {
        path: PathBuf::from(r"Z:\not-opened\..\odd LUT .cube"),
        strength: 1.0,
    });
    clip.effects.color = Some(ColorAdjust {
        brightness: -0.0,
        ..ColorAdjust::NEUTRAL
    });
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
fn lut_strength_only_retains_exact_path_bits_partner_state_and_source_guards() {
    let (original, id) = fixture();
    for path in [
        PathBuf::from(r"Z:\not-opened\..\odd LUT .cube"),
        PathBuf::new(),
    ] {
        for (ppm, strength) in [(0, 0.0), (500_000, 0.5), (1_000_000, 1.0)] {
            let mut actual = original.clone();
            actual.tracks[0].clips[0].effects.lut.as_mut().unwrap().path = path.clone();
            let mut expected = actual.clone();
            expected.tracks[0].clips[0]
                .effects
                .lut
                .as_mut()
                .unwrap()
                .strength = strength;
            set(&mut actual, id, ppm).unwrap();
            assert_eq!(actual, expected);
            assert_eq!(
                actual.tracks[0].clips[0]
                    .effects
                    .lut
                    .as_ref()
                    .unwrap()
                    .path
                    .as_os_str(),
                path.as_os_str()
            );
            let bytes = serde_json::to_vec(&actual).unwrap();
            set(&mut actual, id, ppm).unwrap();
            assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
            expected.tracks[0].clips[0].effects.lut = None;
            clear(&mut actual, id).unwrap();
            assert_eq!(actual, expected);
            clear(&mut actual, id).unwrap();
            assert_eq!(actual, expected);
            assert!(set(&mut actual, id, ppm).is_err());
            assert_eq!(actual, expected);
        }
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0]
        .effects
        .lut
        .as_mut()
        .unwrap()
        .strength = -0.0;
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(&mut actual, id, 0).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    assert_eq!(
        actual.tracks[0].clips[0]
            .effects
            .lut
            .as_ref()
            .unwrap()
            .strength
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut actual = original.clone();
        actual.tracks[0].clips[0]
            .effects
            .lut
            .as_mut()
            .unwrap()
            .strength = invalid;
        let mut expected = original.clone();
        expected.tracks[0].clips[0].effects.lut = None;
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, expected);
    }
    for ppm in [1_000_001, u64::MAX] {
        let mut actual = original.clone();
        assert!(set(&mut actual, id, ppm).is_err());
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
        // Equality and removal retain the original identity/source/lock admission.
        assert!(set(&mut actual, target, 1_000_000).is_err());
        assert!(clear(&mut actual, target).is_err());
        assert_eq!(actual, before, "set/clear guard{reason}");
    }
}

fn op(id: ClipId) -> Edit {
    Edit::SetClipLutStrength {
        clip: U64(id.0),
        strength_ppm: U64(500_000),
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
fn lut_focused_batch_retains_one_undo_atomic_rollback_noop_and_both_fixedpoint_guards() {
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
    let result = edits::apply(&mut app, &[op(id)], "Generated LUT strength").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::SetClipLutStrength { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .effects
        .lut
        .as_mut()
        .unwrap()
        .strength = 0.5;
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal LUT strength")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::ClearClipLut { clip: U64(id.0) },
            Edit::ClearClipLut {
                clip: U64(u64::MAX),
            },
        ],
        "Atomic refused LUT removal",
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
    for edit in [op(id), Edit::ClearClipLut { clip: U64(id.0) }] {
        assert_eq!(
            edits::apply(&mut app, &[edit], "Refuse stale wrapper")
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
