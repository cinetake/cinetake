//! Generated scoped PCM routing, local clocks and pre-ancestor observations.

use std::sync::Arc;

use ct_engine::audio_levels::scopes::{
    ResolvedSource, ScopeLimits, ScopeManifest, ScopedEvaluator, ScopedRequest, SourceKey,
};
use ct_engine::audio_levels::{
    LevelEvaluator, PayloadMode, SpectrumSnapshot, StereoEnvelope, WINDOW_BUCKETS,
};
use ct_engine::mixer::TrackBusMixer;
use ct_model::annotation::AudioVisualizerSource as Binding;
use ct_model::{
    Annotation, Clip, ClipId, ClipSource, Group, Project, Speed, Time, Timeline, TrackId,
};

#[path = "audio_scoped_routing/ancestors.rs"]
mod ancestors;
#[path = "audio_scoped_routing/clock.rs"]
mod clock;
#[path = "audio_envelopes_integration/oracle.rs"]
mod envelope_oracle;
#[path = "audio_scoped_routing/helpers.rs"]
mod helpers;
use helpers::*;
#[path = "audio_spectrum_integration/oracle.rs"]
mod oracle;
#[path = "audio_levels_integration/support.rs"]
mod support;
use support::{BUCKET, Fixture, RATE, at_bucket_end, near, peaks, reference_pcm};

#[test]
fn equal_ids_in_root_and_sibling_scopes_route_real_audio_in_every_payload_mode() {
    let fixture = Fixture::new(2);
    let path = fixture.project().media[0].path.clone();
    for mode in [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ] {
        let mut left = fixture.project();
        left.timeline.tracks[0].volume = 0.5;
        let target = left.timeline.tracks[0].id;
        let left_annotation =
            add_visual(&mut left.timeline, 1, mode, Binding::TrackPreMaster(target));
        let mut right = fixture.project();
        right.timeline.tracks[0].volume = 0.25;
        let right_annotation = add_visual(
            &mut right.timeline,
            1,
            mode,
            Binding::TrackPreMaster(target),
        );
        assert_eq!(right.timeline.tracks[0].id, target);
        assert_eq!(
            left_annotation, right_annotation,
            "equal IDs are deliberately local"
        );
        let left_pcm = bus_pcm(Arc::new(left.clone()), target, 120);
        let right_pcm = bus_pcm(Arc::new(right.clone()), target, 120);
        near(
            peaks(&left_pcm)[9],
            [0.0625, 0.015625],
            "left gain sentinel",
        );
        near(
            peaks(&right_pcm)[9],
            [0.03125, 0.0078125],
            "right gain sentinel",
        );

        let mut root = fixture.project();
        assert_eq!(root.timeline.tracks[0].id, target);
        let left_group = add_group(&mut root.timeline, 1, left.timeline, [0, 3_000, 0], 1.0);
        let right_group = add_group(&mut root.timeline, 2, right.timeline, [0, 3_000, 0], 1.0);
        assert_ne!(left_group, right_group);
        let root_annotation =
            add_visual(&mut root.timeline, 3, mode, Binding::TrackPreMaster(target));
        let composition = add_visual(&mut root.timeline, 4, mode, Binding::Composition);
        let root = Arc::new(root);
        let root_pcm = bus_pcm(root.clone(), target, 120);
        let composition_pcm = reference_pcm(root.clone(), 0, 120 * BUCKET, 137);
        near(peaks(&root_pcm)[9], [0.125, 0.03125], "root gain sentinel");
        near(
            peaks(&composition_pcm)[9],
            [0.21875, 0.0546875],
            "combined sentinel",
        );
        let manifest = Arc::new(ScopeManifest::new(root, ScopeLimits::default()).unwrap());
        assert_eq!(manifest.sources().len(), 4);
        for (scope, annotation, key, pcm) in [
            (vec![], root_annotation, local(&[], target), &root_pcm),
            (
                vec![left_group],
                left_annotation,
                local(&[left_group], target),
                &left_pcm,
            ),
            (
                vec![right_group],
                right_annotation,
                local(&[right_group], target),
                &right_pcm,
            ),
            (
                vec![],
                composition,
                SourceKey::Composition,
                &composition_pcm,
            ),
        ] {
            let expected = oracle::expected(pcm);
            let mut evaluator = ScopedEvaluator::new(manifest.clone(), key).unwrap();
            for count in [1, 4, 5, 10, 60, 100, 120, 4, 5, 99] {
                let request = source(&manifest, &scope, annotation, at_bucket_end(count));
                assert_eq!(request.time(), at_bucket_end(count));
                assert_summary(&mut evaluator, &request, mode, &expected[count - 1]);
            }
            assert_eq!(evaluator.completed_buckets(), 120);
            let future = source(&manifest, &scope, annotation, at_bucket_end(121));
            assert_eq!(evaluator.cached(&future).unwrap(), None);
        }
    }
    cleanup(fixture, &path);
}
