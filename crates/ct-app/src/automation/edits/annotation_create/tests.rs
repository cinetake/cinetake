//! Ordinary constructors/theme/insertion authority, exact destination and existing history.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Group,
    camera::CompositionCamera,
    project_theme::{ProjectTheme, ThemePalette},
    timeline::MIN_CLIP_DURATION,
};
use egui::Context;

fn fixture() -> (Project, TrackId) {
    let mut p = Project::default();
    let track = p.timeline.tracks[0].id;
    p.theme = Some(ProjectTheme {
        font: "Retained literal family".into(),
        palette: ThemePalette {
            fill: [10, 20, 30, 200],
            text: [40, 50, 60, 255],
            stroke: [70, 80, 90, 255],
            shadow: [100, 110, 120, 150],
        },
    });
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(3000),
                Time::from_millis(1000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p.timeline.captions.add(
        Time::from_millis(3200),
        Time::from_millis(3700),
        "Retained caption".into(),
    );
    p.timeline
        .add_marker(Time::from_millis(500), "Retained marker");
    p.timeline.camera = Some(CompositionCamera::default());
    (p, track)
}
#[test]
fn annotation_creation_is_exact_themed_constructor_and_model_allocator_with_pending_reservations() {
    let (mut original, track) = fixture();
    let pending = original.timeline.new_clip_id();
    for (kind, mut expected_annotation) in [
        (
            AnnotationCreateKind::Text {
                text: " <b>Literal</b>\nç•Œ ".into(),
            },
            Annotation::text(" <b>Literal</b>\nç•Œ "),
        ),
        (
            AnnotationCreateKind::Shape {
                shape: AnnotationCreateShape::RoundedRectangle,
            },
            Annotation::shape(ShapeKind::RoundedRectangle, [255; 4]),
        ),
        (AnnotationCreateKind::Line {}, Annotation::arrow([255; 4])),
        (
            AnnotationCreateKind::Region {
                effect: AnnotationRegionKind::Spotlight,
            },
            Annotation::effect(EffectKind::Spotlight),
        ),
    ] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        expected.theme_annotation(&mut expected_annotation);
        let ordinary = expected
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_millis(500),
                    Time::from_millis(1000),
                    ClipSource::Annotation(Box::new(expected_annotation)),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let created = insert(
            &mut actual,
            track,
            Time::from_millis(500).ticks(),
            Time::from_millis(1000).ticks(),
            &kind,
        )
        .unwrap();
        assert_eq!(created, ordinary);
        assert_ne!(created, pending);
        assert_eq!(actual, expected);
        assert_eq!(actual.timeline.captions, original.timeline.captions);
        assert_eq!(actual.timeline.camera, original.timeline.camera);
        assert_eq!(actual.timeline.markers, original.timeline.markers);
        assert_eq!(actual.timeline.tracks[1], original.timeline.tracks[1]);
    }
    // A loaded MAX cursor/occupied identity still goes through the existing bounded-gap allocator.
    let mut saved = serde_json::to_value(&original).unwrap();
    saved["timeline"]["next_id"] = serde_json::json!(u64::MAX);
    saved["timeline"]["tracks"][1]["id"] = serde_json::json!(u64::MAX);
    let mut loaded: Project = serde_json::from_value(saved).unwrap();
    let mut ordinary = loaded.clone();
    let expected = ordinary
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                MIN_CLIP_DURATION,
                ClipSource::Annotation(Box::new(Annotation::arrow([255; 4]))),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let actual = insert(
        &mut loaded,
        track,
        0,
        MIN_CLIP_DURATION.ticks(),
        &AnnotationCreateKind::Line {},
    )
    .unwrap();
    assert_eq!(actual, expected);
    assert_eq!(
        actual.0, 2,
        "loaded TrackId1 is occupied; freed TrackId2 is the first native allocator gap"
    );
}
#[test]
fn annotation_creation_refuses_ambiguous_locked_magnetic_overlap_invalid_interval_or_text_atomically()
 {
    let (original, track) = fixture();
    let kind = AnnotationCreateKind::Line {};
    for reason in 0..6 {
        let mut actual = original.clone();
        let target = if reason == 0 {
            TrackId(u64::MAX)
        } else {
            track
        };
        match reason {
            1 => actual.timeline.tracks[1].id = track,
            2 => actual.timeline.tracks[0].locked = true,
            3 => {
                actual.timeline.tracks[0].clips.clear();
                actual.timeline.tracks[0].magnetic = true;
            }
            4 => actual.timeline.tracks[0].magnetic = true,
            5 => {}
            _ => {}
        }
        let before = actual.clone();
        let start = if reason == 5 {
            Time::from_millis(3500)
        } else {
            Time::ZERO
        };
        assert!(
            insert(
                &mut actual,
                target,
                start.ticks(),
                Time::from_millis(1000).ticks(),
                &kind
            )
            .is_err()
        );
        assert_eq!(actual, before, "guard{reason}");
    }
    for (start, duration) in [
        (-1, MIN_CLIP_DURATION.ticks()),
        (0, 0),
        (0, MIN_CLIP_DURATION.ticks() - 1),
        (i64::MAX, MIN_CLIP_DURATION.ticks()),
    ] {
        let mut actual = original.clone();
        assert!(insert(&mut actual, track, start, duration, &kind).is_err());
        assert_eq!(actual, original);
    }
    for text in ["bad\0text".into(), "x".repeat(MAX_TEXT_BYTES + 1)] {
        let mut actual = original.clone();
        assert!(
            insert(
                &mut actual,
                track,
                0,
                MIN_CLIP_DURATION.ticks(),
                &AnnotationCreateKind::Text { text }
            )
            .is_err()
        );
        assert_eq!(actual, original);
    }
}
fn op(track: TrackId, start: Time) -> Edit {
    Edit::AddAnnotation {
        track: U64(track.0),
        start: I64(start.ticks()),
        duration: I64(Time::from_millis(1000).ticks()),
        kind: AnnotationCreateKind::Text {
            text: "Generated literal text".into(),
        },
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
fn annotation_creation_actor_is_one_undo_rolls_back_later_failure_and_refuses_child_before_mutation()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (project, track) = fixture();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    let old_clip = app.root_project().timeline.tracks[0].clips[0].id;
    app.state.selection = vec![old_clip];
    app.state.playhead = Time(7);
    app.state.timeline.range = Some((Time(1), Time(8)));
    let original = app.root_project().clone();
    let before = history(&app);
    let view = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let result = edits::apply(
        &mut app,
        &[op(track, Time::ZERO)],
        "Generated annotation creation",
    )
    .unwrap();
    assert!(result.changed);
    let [EditResult::AddAnnotation { clip }] = result.operations.as_slice() else {
        panic!("creation result")
    };
    let id = ClipId(clip.0);
    let changed = app.root_project().clone();
    let mut expected = original.clone();
    let mut a = Annotation::text("Generated literal text");
    expected.theme_annotation(&mut a);
    let expected_id = expected
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Annotation(Box::new(a)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    assert_eq!(id, expected_id);
    assert_eq!(changed, expected);
    let changed_history = history(&app);
    let failed = edits::apply(
        &mut app,
        &[
            op(track, Time::from_millis(1500)),
            op(TrackId(u64::MAX), Time::ZERO),
        ],
        "Atomic refused creation",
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
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        view
    );
    // Snapshot allocation may numerically reuse an ID after Undo; refs/retry fencing is the Session's responsibility.
    let mut root = Project::default();
    let group = root
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(original.timeline.clone()))),
                Time::ZERO,
                Some(Time::from_millis(4000)),
            ),
        )
        .unwrap();
    app.doc = Document::new(root, None);
    assert!(app.doc.editor.focus(vec![group]));
    let child_before = app.root_project().clone();
    let child_history = history(&app);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::RenameClip {
                clip: U64(old_clip.0),
                name: Some("Must not apply".into()),
            },
            op(track, Time::ZERO),
        ],
        "Refuse child creation upfront",
    )
    .err()
    .unwrap();
    assert_eq!(failed.code, Code::InvalidEdit);
    assert_eq!(app.root_project(), &child_before);
    assert_eq!(history(&app), child_history);
}

#[test]
fn visualizer_creation_reuses_exact_themed_constructors_default_routing_and_single_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (project, track) = fixture();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    for (visualizer, mut expected_annotation, expected_size) in [
        (
            AnnotationCreateVisualizer::Levels,
            Annotation::audio_level_bars(),
            [240.0, 240.0],
        ),
        (
            AnnotationCreateVisualizer::Waveform,
            Annotation::audio_waveform(),
            [640.0, 240.0],
        ),
        (
            AnnotationCreateVisualizer::Spectrum,
            Annotation::audio_spectrum(),
            [640.0, 240.0],
        ),
    ] {
        app.doc = Document::new(project.clone(), None);
        let old_clip = app.root_project().timeline.tracks[0].clips[0].id;
        app.state.selection = vec![old_clip];
        app.state.playhead = Time(7);
        app.state.timeline.range = Some((Time(1), Time(8)));
        let original = app.root_project().clone();
        let before = history(&app);
        let view = (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range,
        );
        let mut expected = original.clone();
        expected.theme_annotation(&mut expected_annotation);
        assert_eq!(expected_annotation.size, expected_size);
        assert_eq!(
            expected_annotation.audio_source,
            ct_model::annotation::AudioVisualizerSource::Composition
        );
        assert_eq!(
            expected_annotation.spectrum_bands,
            ct_model::annotation::SpectrumBandCount::ThirtyTwo
        );
        assert!(expected_annotation.text.is_none());
        assert!(expected_annotation.sketch.is_none());
        assert!(expected_annotation.freehand.is_none());
        let expected_id = expected
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_millis(500),
                    Time::from_millis(1000),
                    ClipSource::Annotation(Box::new(expected_annotation)),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let result = edits::apply(
            &mut app,
            &[Edit::AddAnnotation {
                track: U64(track.0),
                start: I64(Time::from_millis(500).ticks()),
                duration: I64(Time::from_millis(1000).ticks()),
                kind: AnnotationCreateKind::Visualizer { visualizer },
            }],
            "Generated standard visualizer",
        )
        .unwrap();
        assert!(result.changed);
        assert_eq!(
            result.operations,
            vec![EditResult::AddAnnotation {
                clip: U64(expected_id.0)
            }]
        );
        assert_eq!(app.root_project(), &expected);
        assert_eq!(
            (
                app.state.selection.clone(),
                app.state.playhead,
                app.state.timeline.range
            ),
            view
        );
        assert!(app.doc.editor.undo());
        assert_eq!(app.root_project(), &original);
        assert_eq!(app.doc.editor.undo_id(), before.1);
        assert!(app.doc.editor.redo());
        assert_eq!(app.root_project(), &expected);
    }
}
