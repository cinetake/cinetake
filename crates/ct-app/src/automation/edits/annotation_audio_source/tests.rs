//! Current local IDs and metadata only; no decoder, signal, device or output use.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Annotation, Clip, Group, Project, Time,
    annotation::{Shadow, ShapeKind},
};
use egui::Context;

fn fixture() -> (Timeline, ClipId, TrackId) {
    let mut a = Annotation::audio_spectrum();
    a.style.fill = Some([10, 20, 30, 200]);
    a.style.shadow = Some(Shadow::default());
    a.style.corner_radius = -0.0;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Annotation(Box::new(a)),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained spectrum".into());
    clip.transform
        .position
        .set_at(Time::from_millis(77), [4.0, 8.0], true);
    let mut timeline = Timeline::with_tracks(3);
    timeline.tracks[1].id = TrackId(77);
    timeline.tracks[1].locked = true;
    timeline.tracks[1].muted = true;
    timeline.tracks[1].hidden = true;
    let id = timeline.insert_clip(0, clip.clone()).unwrap();
    timeline.insert_clip(2, clip).unwrap();
    timeline.add_marker(Time::from_millis(500), "Retained marker");
    (timeline, id, TrackId(77))
}
fn annotation(t: &mut Timeline) -> &mut Annotation {
    let ClipSource::Annotation(a) = &mut t.tracks[0].clips[0].source else {
        panic!("visualizer fixture")
    };
    a
}
fn selected(id: TrackId) -> AnnotationAudioSource {
    AnnotationAudioSource::Track { track: U64(id.0) }
}
#[test]
fn visualizer_source_uses_exact_saved_local_id_allows_source_flags_and_repairs_missing_binding() {
    let (original, id, source) = fixture();
    for kind in [
        AnnotationKind::AudioSpectrum,
        AnnotationKind::AudioLevelBars,
        AnnotationKind::AudioWaveform,
    ] {
        let mut actual = original.clone();
        annotation(&mut actual).kind = kind;
        let mut expected = actual.clone();
        annotation(&mut expected).audio_source = AudioVisualizerSource::TrackPreMaster(source);
        set_source(&mut actual, id, &selected(source)).unwrap();
        assert_eq!(actual, expected);
        let bytes = serde_json::to_vec(&actual).unwrap();
        set_source(&mut actual, id, &selected(source)).unwrap();
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
        let own = actual.tracks[0].id;
        set_source(&mut actual, id, &selected(own)).unwrap();
        annotation(&mut expected).audio_source = AudioVisualizerSource::TrackPreMaster(own);
        assert_eq!(actual, expected);
        set_source(&mut actual, id, &AnnotationAudioSource::Unbound {}).unwrap();
        annotation(&mut expected).audio_source = AudioVisualizerSource::Unbound;
        assert_eq!(actual, expected);
        annotation(&mut actual).audio_source = AudioVisualizerSource::TrackPreMaster(TrackId(999));
        set_source(&mut actual, id, &AnnotationAudioSource::Composition {}).unwrap();
        annotation(&mut expected).audio_source = AudioVisualizerSource::Composition;
        assert_eq!(actual, expected);
    }
    let mut missing = original.clone();
    assert!(set_source(&mut missing, id, &selected(TrackId(999))).is_err());
    assert_eq!(missing, original);
    let mut ambiguous = original.clone();
    ambiguous.tracks[2].id = source;
    annotation(&mut ambiguous).audio_source = AudioVisualizerSource::TrackPreMaster(source);
    let before = ambiguous.clone();
    assert!(set_source(&mut ambiguous, id, &selected(source)).is_err());
    assert_eq!(ambiguous, before);
}
#[test]
fn spectrum_bands_only_changes_exact_spectrum_slot_with_noop_identity_source_and_lock_guards() {
    let (original, id, _) = fixture();
    for (bands, model) in [
        (8, SpectrumBandCount::Eight),
        (16, SpectrumBandCount::Sixteen),
        (32, SpectrumBandCount::ThirtyTwo),
    ] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        annotation(&mut expected).spectrum_bands = model;
        set_bands(&mut actual, id, bands).unwrap();
        assert_eq!(actual, expected);
        let bytes = serde_json::to_vec(&actual).unwrap();
        set_bands(&mut actual, id, bands).unwrap();
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    }
    for bands in [0, 12, 255] {
        let mut bad = original.clone();
        assert!(set_bands(&mut bad, id, bands).is_err());
        assert_eq!(bad, original);
    }
    for kind in [
        AnnotationKind::AudioLevelBars,
        AnnotationKind::AudioWaveform,
    ] {
        let mut bad = original.clone();
        annotation(&mut bad).kind = kind;
        let before = bad.clone();
        assert!(set_bands(&mut bad, id, 32).is_err());
        assert_eq!(bad, before);
    }
    for reason in 0..5 {
        let mut bad = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => bad.tracks[2].clips[0].id = id,
            2 => bad.tracks[0].locked = true,
            3 => bad.tracks[0].clips[0].source = ClipSource::Color([255; 4]),
            4 => {
                bad.tracks[0].clips[0].source = ClipSource::Annotation(Box::new(Annotation::shape(
                    ShapeKind::Rectangle,
                    [255; 4],
                )))
            }
            _ => {}
        }
        let before = bad.clone();
        assert!(set_source(&mut bad, target, &AnnotationAudioSource::Composition {}).is_err());
        assert!(set_bands(&mut bad, target, 32).is_err());
        assert_eq!(bad, before, "guard{reason}");
    }
}
fn route(id: ClipId, source: TrackId) -> Edit {
    Edit::SetAnnotationAudioSource {
        clip: U64(id.0),
        source: selected(source),
    }
}
fn bands(id: ClipId) -> Edit {
    Edit::SetAnnotationSpectrumBands {
        clip: U64(id.0),
        bands: 8,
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
fn visualizer_scoped_mixed_batch_is_one_undo_atomic_noop_and_both_fixedpoint_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (child, id, source) = fixture();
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
    let result = edits::apply(
        &mut app,
        &[route(id, source), bands(id)],
        "Generated local visualizer settings",
    )
    .unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![
            EditResult::SetAnnotationAudioSource { clip: U64(id.0) },
            EditResult::SetAnnotationSpectrumBands { clip: U64(id.0) }
        ]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    let a = annotation(expected.timeline.at_path_mut(&[group]).unwrap());
    a.audio_source = AudioVisualizerSource::TrackPreMaster(source);
    a.spectrum_bands = SpectrumBandCount::Eight;
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(
            &mut app,
            &[route(id, source), bands(id)],
            "Equal visualizer settings"
        )
        .unwrap()
        .changed
    );
    assert_eq!(history(&app), changed_history);
    let failed = edits::apply(
        &mut app,
        &[
            Edit::SetAnnotationAudioSource {
                clip: U64(id.0),
                source: AnnotationAudioSource::Composition {},
            },
            bands(ClipId(u64::MAX)),
        ],
        "Atomic refused visualizer settings",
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
    for operation in [route(id, source), bands(id)] {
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
