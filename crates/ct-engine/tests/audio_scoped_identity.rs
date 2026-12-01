//! One synchronous source owner rejects foreign requests before touching history.

use std::cell::Cell;
use std::sync::Arc;

use ct_engine::audio_levels::scopes::{
    ExecutionError, ResolvedSource, ScopeLimits, ScopeManifest, ScopedEvaluator, ScopedRequest,
    SourceKey,
};
use ct_engine::audio_levels::{
    LevelError, PayloadMode, StereoEnvelope, StereoPeak, WINDOW_BUCKETS,
};
use ct_model::annotation::AudioVisualizerSource as Binding;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Project, Time, TrackId};

// The existing generated fixture serves multiple suites with different oracles.
#[allow(dead_code)]
#[path = "audio_levels_integration/support.rs"]
mod support;
use support::{Fixture, at_bucket_end, near};

#[path = "audio_scoped_identity/fixture.rs"]
mod fixture;
use fixture::*;
#[path = "audio_scoped_identity/cache.rs"]
mod cache;
#[path = "audio_scoped_identity/terminal.rs"]
mod terminal;

#[test]
fn actual_owner_and_source_are_checked_for_every_evaluation_and_cached_read() {
    let fixture = Fixture::new(2);
    let (project, first, second) = routed(&fixture, PayloadMode::Spectrum);
    let accepted = manifest(project.clone());
    let same_arc_new_manifest = manifest(project.clone());
    let mut other_project = project.as_ref().clone();
    other_project.timeline.tracks[0].volume = 0.75;
    let different_project = manifest(Arc::new(other_project));
    assert!(Arc::ptr_eq(
        accepted.project(),
        same_arc_new_manifest.project()
    ));
    assert!(!Arc::ptr_eq(
        accepted.project(),
        different_project.project()
    ));

    let mut evaluator = ScopedEvaluator::new(accepted.clone(), key(first.0)).unwrap();
    let prefix_request = request(&accepted, first.1, 10);
    let prefix = evaluator
        .evaluate_spectrum(&prefix_request, || false)
        .unwrap();
    near(
        prefix.window.last().unwrap().peak().0,
        [0.0625, 0.015625],
        "known selected gain",
    );
    for (owner, annotation) in [
        (&accepted, second.1),
        (&same_arc_new_manifest, first.1),
        (&different_project, first.1),
    ] {
        let foreign = request(owner, annotation, 80);
        reject_all(&mut evaluator, &foreign);
        assert_eq!(evaluator.completed_buckets(), 10);
        assert!(!evaluator.is_interrupted());
        assert!(
            evaluator.cached_spectrum(&prefix_request).unwrap().unwrap() == prefix,
            "foreign requests cannot replace or poison the accepted prefix"
        );
    }
    let later = request(&accepted, first.1, 80);
    near(
        evaluator.evaluate(&later, || false).unwrap().0,
        [0.4375, 0.21875],
        "valid continuation after rejection",
    );
    assert_eq!(evaluator.completed_buckets(), 80);
    drop(evaluator);
}

fn reject_all(evaluator: &mut ScopedEvaluator, foreign: &ResolvedSource<'_>) {
    let calls = Cell::new(0);
    let stop = || {
        calls.set(calls.get() + 1);
        true
    };
    assert!(matches!(
        evaluator.evaluate(foreign, stop),
        Err(ExecutionError::MismatchedRequest)
    ));
    assert!(matches!(
        evaluator.evaluate_window(foreign, stop),
        Err(ExecutionError::MismatchedRequest)
    ));
    assert!(matches!(
        evaluator.evaluate_spectrum(foreign, stop),
        Err(ExecutionError::MismatchedRequest)
    ));
    assert!(matches!(
        evaluator.cached(foreign),
        Err(ExecutionError::MismatchedRequest)
    ));
    assert!(matches!(
        evaluator.cached_envelope(foreign),
        Err(ExecutionError::MismatchedRequest)
    ));
    assert!(matches!(
        evaluator.cached_window(foreign),
        Err(ExecutionError::MismatchedRequest)
    ));
    assert!(matches!(
        evaluator.cached_spectrum(foreign),
        Err(ExecutionError::MismatchedRequest)
    ));
    assert_eq!(
        calls.get(),
        0,
        "identity rejection precedes the cancellation callback"
    );
}

#[test]
fn unadmitted_keys_and_unbound_annotations_cannot_construct_a_source_owner() {
    let mut project = Project::default();
    let mut value = Annotation::audio_level_bars();
    value.audio_source = Binding::Unbound;
    let id = add_annotation(&mut project, value);
    let empty = manifest(Arc::new(project));
    assert!(matches!(
        empty.request(&[], id, Time::ZERO).unwrap(),
        ScopedRequest::Unbound
    ));
    for wanted in [
        SourceKey::Composition,
        key(TrackId(900)),
        SourceKey::LocalTrack {
            scope: vec![ClipId(900)],
            track: TrackId(1),
        },
    ] {
        match ScopedEvaluator::new(empty.clone(), wanted.clone()) {
            Err(ExecutionError::UnadmittedSource(found)) => assert_eq!(found, wanted),
            Err(error) => panic!("unexpected construction error: {error:?}"),
            Ok(_) => panic!("unadmitted key constructed an evaluator"),
        }
    }
}
