//! Generated PCM through the real multi-source worker, without devices.
use std::sync::Arc;

use ct_engine::audio_levels::scopes::{
    ResolvedSource, ScopeLimits, ScopeManifest, ScopedEvaluator, ScopedLookup, ScopedRequest,
    ScopedWorker, SourceKey,
};
use ct_engine::audio_levels::{PayloadMode, SpectrumSnapshot, StereoEnvelope, WINDOW_BUCKETS};
use ct_engine::mixer::TrackBusMixer;
use ct_model::annotation::AudioVisualizerSource as Binding;
use ct_model::{
    Annotation, Clip, ClipId, ClipSource, Group, Project, Speed, Time, Timeline, TrackId,
};

#[path = "audio_scoped_worker_routing/driver.rs"]
mod driver;
use driver::Running;
#[path = "audio_envelopes_integration/oracle.rs"]
mod envelope_oracle;
#[path = "audio_scoped_worker_routing/fixture.rs"]
mod fixture;
use fixture::*;
#[path = "audio_spectrum_integration/oracle.rs"]
mod oracle;
#[path = "audio_scoped_worker_routing/replacement.rs"]
mod replacement;
// The shared generated fixture has additional helpers used by other suites.
#[allow(dead_code)]
#[path = "audio_levels_integration/support.rs"]
mod support;
use support::{BUCKET, Fixture, RATE, at_bucket_end, near};

#[test]
fn two_nested_sources_keep_full_sidechains_and_mapped_frozen_local_history() {
    let fixture = Fixture::new(3);
    let file = fixture.project().media[0].path.clone();
    let case = case(&fixture, [PayloadMode::Spectrum; 2], true);
    let expected = case.references([220, 80]);
    assert!(expected[0][219].window[99].peak().0[0] > 0.0001);
    near(
        expected[1][79].window[99].peak().0,
        [0.21875, 0.109375],
        "independent second-source gain",
    );
    let mut filtered = case.locals[0].clone();
    filtered.timeline.tracks[1].muted = true;
    let without_key = oracle::expected(&bus_pcm(Arc::new(filtered), case.specs[0].track, 220));
    assert!(
        (without_key[219].window[99].peak().0[0] - expected[0][219].window[99].peak().0[0]).abs()
            > 0.003,
        "the first local source must actually depend on its unselected sidechain"
    );
    assert_ne!(expected[0][219].bands, expected[1][79].bands);
    let manifest = case.manifest(240);
    let requests = [
        case.request(&manifest, 0, Time::from_millis(1_700)),
        case.request(&manifest, 1, Time::from_millis(1_700)),
    ];
    assert_eq!(requests[0].time(), Time::from_millis(2_200));
    assert_eq!(requests[1].time(), Time::from_millis(800));
    assert_eq!(requests[0].completed_buckets(), 220);
    assert_eq!(requests[1].completed_buckets(), 80);
    for index in 0..2 {
        let mut synchronous =
            ScopedEvaluator::new(manifest.clone(), case.specs[index].key()).unwrap();
        oracle::assert_snapshot(
            &synchronous
                .evaluate_spectrum(&requests[index], || false)
                .unwrap(),
            expected[index].last().unwrap(),
            "synchronous independent context control",
        );
    }
    let running = Running::new(manifest.clone());
    running
        .worker()
        .request_frame(&manifest, &requests, 0)
        .unwrap();
    // No completion-order timing assumption: held-worker tests prove fairness.
    for index in [1, 0] {
        assert_ready(
            &running,
            &requests[index],
            PayloadMode::Spectrum,
            expected[index].last().unwrap(),
        );
    }
    let held = case.request(&manifest, 0, Time::from_millis(9_000));
    assert_eq!(held.time(), requests[0].time());
    assert_ready(&running, &held, PayloadMode::Spectrum, &expected[0][219]);
    let backward = case.request(&manifest, 1, Time::from_millis(1_000));
    assert_eq!(backward.time(), Time::from_millis(100));
    assert_ready(&running, &backward, PayloadMode::Spectrum, &expected[1][9]);
    running.worker().request_frame(&manifest, &[], 0).unwrap();
    assert_ready(&running, &held, PayloadMode::Spectrum, &expected[0][219]);
    running.finish();
    cleanup(fixture, &file);
}

#[test]
fn mixed_payload_sources_publish_page_boundaries_and_prefetch_without_crossing_clocks() {
    let fixture = Fixture::new(3);
    let file = fixture.project().media[0].path.clone();
    for modes in [
        [PayloadMode::Peaks, PayloadMode::Waveform],
        [PayloadMode::Waveform, PayloadMode::Spectrum],
        [PayloadMode::Spectrum, PayloadMode::Peaks],
    ] {
        let case = case(&fixture, modes, false);
        let expected = case.references([132; 2]);
        let manifest = case.manifest(132);
        assert!(
            manifest
                .sources()
                .iter()
                .all(|source| source.config.max_buckets == 132)
        );
        let requests = [
            case.at_count(&manifest, 0, 129),
            case.at_count(&manifest, 1, 129),
        ];
        let running = Running::new(manifest.clone());
        running
            .worker()
            .request_frame(&manifest, &requests, 3)
            .unwrap();
        for index in 0..2 {
            let mut synchronous =
                ScopedEvaluator::new(manifest.clone(), case.specs[index].key()).unwrap();
            for count in [132, 0, 4, 5, 63, 64, 65, 127, 128, 129] {
                let request = case.at_count(&manifest, index, count);
                assert_eq!(request.time(), at_bucket_end(count));
                let wanted = if count == 0 {
                    SpectrumSnapshot {
                        window: [StereoEnvelope::default(); WINDOW_BUCKETS],
                        bands: None,
                    }
                } else {
                    expected[index][count - 1]
                };
                assert_synchronous(&mut synchronous, &request, modes[index], &wanted);
                assert_ready(&running, &request, modes[index], &wanted);
            }
            let at = case.at_count(&manifest, index, 132);
            if modes[index] == PayloadMode::Peaks {
                assert!(matches!(
                    running.settled(|| running.worker().lookup_window(&at)),
                    ScopedLookup::Failed(_)
                ));
            }
            if modes[index] != PayloadMode::Spectrum {
                assert!(matches!(
                    running.settled(|| running.worker().lookup_spectrum(&at)),
                    ScopedLookup::Failed(_)
                ));
            }
        }
        running.finish();
    }
    cleanup(fixture, &file);
}

fn assert_synchronous(
    evaluator: &mut ScopedEvaluator,
    request: &ResolvedSource<'_>,
    mode: PayloadMode,
    expected: &SpectrumSnapshot,
) {
    match mode {
        PayloadMode::Peaks => near(
            evaluator.evaluate(request, || false).unwrap().0,
            expected.window[99].peak().0,
            "synchronous peak control",
        ),
        PayloadMode::Waveform => envelope_oracle::assert_window(
            &evaluator.evaluate_window(request, || false).unwrap(),
            &expected.window,
            "synchronous window control",
        ),
        PayloadMode::Spectrum => oracle::assert_snapshot(
            &evaluator.evaluate_spectrum(request, || false).unwrap(),
            expected,
            "synchronous spectrum control",
        ),
    }
}

fn assert_ready(
    running: &Running,
    request: &ResolvedSource<'_>,
    mode: PayloadMode,
    expected: &SpectrumSnapshot,
) {
    near(
        running.ready(|| running.worker().lookup(request)).0,
        expected.window[99].peak().0,
        "real worker peak projection",
    );
    if mode.supports_waveform() {
        envelope_oracle::assert_window(
            &running.ready(|| running.worker().lookup_window(request)),
            &expected.window,
            "real worker window projection",
        );
    }
    if mode == PayloadMode::Spectrum {
        oracle::assert_snapshot(
            &running.ready(|| running.worker().lookup_spectrum(request)),
            expected,
            "real worker coherent spectrum",
        );
    }
}
