//! Metadata-only scoped demand: identity and modes cannot cross project owners.

use ct_engine::audio_levels::PayloadMode;
use ct_engine::audio_levels::scopes::{
    ScopeError, ScopeLimits, ScopeManifest, ScopedRequest, SourceKey,
};
use ct_model::annotation::{AudioVisualizerSource as Binding, ShapeKind};
use ct_model::{Annotation, Clip, ClipId, ClipSource, Group, Project, Time, Timeline, TrackId};
use std::sync::Arc;

#[path = "audio_scope_identity/helpers.rs"]
mod helpers;
use helpers::*;
#[path = "audio_scope_identity/snapshots.rs"]
mod snapshots;
#[path = "audio_scope_identity/validation.rs"]
mod validation;

#[test]
fn no_declared_audio_source_means_no_history_even_with_ordinary_annotations() {
    let empty = Arc::new(Project::default());
    let empty_manifest = ScopeManifest::new(empty.clone(), ScopeLimits::default()).unwrap();
    assert!(empty_manifest.sources().is_empty());
    assert_eq!(empty_manifest.retained_bytes(), 0);
    assert!(Arc::ptr_eq(empty_manifest.project(), &empty));

    let mut project = Project::default();
    let id = add(
        &mut project.timeline,
        0,
        Annotation::shape(ShapeKind::Rectangle, [255; 4]),
    );
    let manifest = manifest(project);
    assert!(manifest.sources().is_empty());
    assert!(
        matches!(manifest.request(&[], id, Time::ZERO), Err(ScopeError::NotVisualizer(found)) if found == id)
    );
}

#[test]
fn nested_hidden_composition_annotations_share_one_outer_clock_and_strongest_mode() {
    let mut project = Project::default();
    let root_id = add(&mut project.timeline, 0, Annotation::audio_level_bars());
    let mut child = Timeline::with_tracks(2);
    let wave_id = add(&mut child, 0, Annotation::audio_waveform());
    let spectrum_id = add(&mut child, 1, Annotation::audio_spectrum());
    child.tracks[1].hidden = true;
    let group_id = group(&mut project.timeline, 1, child);
    project.timeline.tracks[1].hidden = true;
    project.timeline.tracks[1].muted = true;
    // Declared sources are admitted even outside their visible interval.
    project.timeline.tracks[1].clips[0].start = Time::from_seconds(500.0);
    project.timeline.tracks[1].clips[0].source_in = Time::from_seconds(3.0);
    let manifest = manifest(project);
    assert_eq!(manifest.sources().len(), 1);
    assert_eq!(manifest.sources()[0].key, SourceKey::Composition);
    assert_eq!(manifest.sources()[0].config.mode, PayloadMode::Spectrum);
    let outer = Time::from_millis(7_230);
    for (path, id) in [
        (Vec::new(), root_id),
        (vec![group_id], wave_id),
        (vec![group_id], spectrum_id),
    ] {
        let ScopedRequest::Source(request) = manifest.request(&path, id, outer).unwrap() else {
            panic!("composition is a declared source");
        };
        assert_eq!(request.source().key, SourceKey::Composition);
        assert_eq!(request.source().config.mode, PayloadMode::Spectrum);
        assert_eq!(
            request.time(),
            outer,
            "Composition remains on the outer clock"
        );
        assert_eq!(request.completed_buckets(), 723);
        assert!(std::ptr::eq(request.source(), &manifest.sources()[0]));
    }
}

#[test]
fn same_source_promotes_mode_but_equal_ids_in_sibling_scopes_remain_distinct() {
    let mut project = Project::default();
    project.timeline.add_track(2);
    project.timeline.add_track(3);
    let root_target = project.timeline.tracks[3].id;
    let root_id = add(
        &mut project.timeline,
        0,
        bound(Annotation::audio_level_bars(), root_target),
    );
    let second_root = add_at(
        &mut project.timeline,
        0,
        bound(Annotation::audio_spectrum(), root_target),
        Time::from_seconds(3.0),
    );

    let mut left = Timeline::with_tracks(2);
    let local_target = left.tracks[1].id;
    let left_id = add(
        &mut left,
        0,
        bound(Annotation::audio_waveform(), local_target),
    );
    let mut right = Timeline::with_tracks(2);
    assert_eq!(right.tracks[1].id, local_target);
    let right_id = add(
        &mut right,
        0,
        bound(Annotation::audio_level_bars(), local_target),
    );
    assert_eq!(
        left_id, right_id,
        "fixture deliberately repeats child ClipIds"
    );
    let left_group = group(&mut project.timeline, 1, left);
    let right_group = group(&mut project.timeline, 2, right);
    let manifest = manifest(project);
    let mut expected = vec![
        (local(&[], root_target), PayloadMode::Spectrum),
        (local(&[left_group], local_target), PayloadMode::Waveform),
        (local(&[right_group], local_target), PayloadMode::Peaks),
    ];
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    let actual: Vec<_> = manifest
        .sources()
        .iter()
        .map(|source| (source.key.clone(), source.config.mode))
        .collect();
    assert_eq!(actual, expected);
    assert!(
        !manifest
            .sources()
            .iter()
            .any(|source| source.key == SourceKey::Composition)
    );
    for (path, id, key, mode) in [
        (
            vec![],
            root_id,
            local(&[], root_target),
            PayloadMode::Spectrum,
        ),
        (
            vec![],
            second_root,
            local(&[], root_target),
            PayloadMode::Spectrum,
        ),
        (
            vec![left_group],
            left_id,
            local(&[left_group], local_target),
            PayloadMode::Waveform,
        ),
        (
            vec![right_group],
            right_id,
            local(&[right_group], local_target),
            PayloadMode::Peaks,
        ),
    ] {
        let ScopedRequest::Source(request) = manifest.request(&path, id, Time::ZERO).unwrap()
        else {
            panic!("bound source");
        };
        assert_eq!(request.source().key, key);
        assert_eq!(request.source().config.mode, mode);
    }
}

#[test]
fn unbound_is_explicit_and_admits_neither_silent_history_nor_composition() {
    let mut project = Project::default();
    let mut value = Annotation::audio_spectrum();
    value.audio_source = Binding::Unbound;
    let id = add(&mut project.timeline, 0, value);
    let manifest = manifest(project);
    assert!(manifest.sources().is_empty());
    assert_eq!(manifest.retained_bytes(), 0);
    assert!(matches!(
        manifest
            .request(&[], id, Time::from_seconds(100.0))
            .unwrap(),
        ScopedRequest::Unbound
    ));
}
