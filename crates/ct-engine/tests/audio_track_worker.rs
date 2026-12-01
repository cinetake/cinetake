//! Public real-decoder publications for immutable composition/track sources.
use std::sync::Arc;

use ct_engine::audio_levels::worker::{LevelWorker, Lookup, SpectrumLookup, WorkerError};
use ct_engine::audio_levels::{
    AnalysisConfig, AnalysisSource, LevelError, PayloadMode, WINDOW_BUCKETS,
};
use ct_model::{Project, Time, TrackId};

#[path = "audio_track_worker/driver.rs"]
mod driver;
// This shared generated fixture intentionally exposes helpers for several suites.
#[path = "audio_envelopes_integration/oracle.rs"]
mod envelope_oracle;
#[path = "audio_spectrum_integration/oracle.rs"]
mod oracle;
#[allow(dead_code)]
#[path = "audio_levels_integration/support.rs"]
mod support;

use driver::Running;
use support::{BUCKET, Fixture, at_bucket_end, near, reference_pcm};

fn config(mode: PayloadMode, max_buckets: usize) -> AnalysisConfig {
    AnalysisConfig { mode, max_buckets }
}

fn project(fixture: &Fixture) -> (Arc<Project>, TrackId, TrackId) {
    let mut project = fixture.project();
    let copied = project.timeline.tracks[0].clips[0].clone();
    project.timeline.insert_clip(1, copied).unwrap();
    project.timeline.tracks[0].volume = 0.5;
    project.timeline.tracks[1].volume = 0.25;
    let first = project.timeline.tracks[0].id;
    let second = project.timeline.tracks[1].id;
    project.timeline.validate().unwrap();
    (Arc::new(project), first, second)
}

fn immediate_peak(running: &Running, at: Time, expected: [f32; 2]) {
    match running.worker().lookup(at) {
        Lookup::Ready(peak) => near(peak.0, expected, "immediate replacement source"),
        Lookup::Pending => {}
        Lookup::Failed(error) => panic!("replacement failed: {error:?}"),
    }
}

#[test]
fn source_only_replacement_of_the_same_project_changes_known_peaks() {
    let fixture = Fixture::new(2);
    let (project, first, second) = project(&fixture);
    let settings = config(PayloadMode::Peaks, 80);
    let running = Running::new(project.clone(), AnalysisSource::Composition, settings);
    let at = at_bucket_end(10);
    running.worker().request(at, 70).unwrap();
    near(
        running.peak(at_bucket_end(80)).0,
        [0.65625, 0.328125],
        "composition prefetched",
    );
    near(
        running.peak(at).0,
        [0.09375, 0.0234375],
        "composition sums both tracks",
    );

    for (source, early, late) in [
        (
            AnalysisSource::RootTrackPreMaster(first),
            [0.0625, 0.015625],
            [0.4375, 0.21875],
        ),
        (
            AnalysisSource::RootTrackPreMaster(second),
            [0.03125, 0.0078125],
            [0.21875, 0.109375],
        ),
    ] {
        running
            .worker()
            .replace_with_source(project.clone(), source, settings)
            .unwrap();
        immediate_peak(&running, at, early);
        running.worker().request(at, 70).unwrap();
        near(
            running.peak(at_bucket_end(80)).0,
            late,
            "same-project new source horizon",
        );
        near(running.peak(at).0, early, "same-project new source prefix");
    }
    // The legacy replacement keeps the effective source rather than resetting to
    // Composition merely because it has no explicit source argument.
    running.worker().replace(project).unwrap();
    immediate_peak(&running, at, [0.03125, 0.0078125]);
    running.worker().request(at, 70).unwrap();
    near(
        running.peak(at_bucket_end(80)).0,
        [0.21875, 0.109375],
        "implicit source preservation",
    );
    running.finish();
}

#[test]
fn source_replacement_keeps_spectrum_waveform_and_peaks_in_one_real_generation() {
    let fixture = Fixture::new(2);
    let (project, first, second) = project(&fixture);
    // This separate reference renders the original one-track source, then applies
    // independently known binary gains. It never uses the source-selector API.
    let dry = reference_pcm(Arc::new(fixture.project()), 0, 120 * BUCKET, 137);
    let scaled = |gain| dry.iter().map(|sample| sample * gain).collect::<Vec<f32>>();
    let expected_first = oracle::expected(&scaled(0.5));
    let expected_second = oracle::expected(&scaled(0.25));
    assert_ne!(expected_first[119].bands, expected_second[119].bands);
    assert!(
        expected_second[119]
            .bands
            .unwrap()
            .0
            .iter()
            .flatten()
            .any(|code| *code > 30_000),
        "the source oracle must contain a non-silent frequency result"
    );

    let settings = config(PayloadMode::Spectrum, 120);
    let running = Running::new(
        project.clone(),
        AnalysisSource::RootTrackPreMaster(first),
        settings,
    );
    assert_eq!(running.spectrum(Time::ZERO).bands, None);
    running.worker().request(at_bucket_end(10), 110).unwrap();
    oracle::assert_snapshot(
        &running.spectrum(at_bucket_end(120)),
        &expected_first[119],
        "first source horizon",
    );
    for count in [4, 5, 10, 80, 101, 120] {
        oracle::assert_snapshot(
            &running.spectrum(at_bucket_end(count)),
            &expected_first[count - 1],
            "first source cached window",
        );
    }

    running
        .worker()
        .replace_with_source(
            project.clone(),
            AnalysisSource::RootTrackPreMaster(second),
            settings,
        )
        .unwrap();
    match running.worker().lookup_spectrum(at_bucket_end(120)) {
        SpectrumLookup::Ready(snapshot) => oracle::assert_snapshot(
            &snapshot,
            &expected_second[119],
            "immediate new coherent source",
        ),
        SpectrumLookup::Pending => {}
        SpectrumLookup::Failed(error) => panic!("source replacement failed: {error:?}"),
    }
    running.worker().request(at_bucket_end(10), 110).unwrap();
    for count in [120, 4, 5, 17, 80, 101] {
        let at = at_bucket_end(count);
        let snapshot = running.spectrum(at);
        oracle::assert_snapshot(
            &snapshot,
            &expected_second[count - 1],
            "second source coherent spectrum",
        );
        envelope_oracle::assert_window(
            &running.window(at),
            &snapshot.window,
            "same-source waveform projection",
        );
        near(
            running.peak(at).0,
            snapshot.window[WINDOW_BUCKETS - 1].peak().0,
            "same-source peak projection",
        );
    }
    near(
        running.peak(at_bucket_end(10)).0,
        [0.03125, 0.0078125],
        "independent new source gain",
    );

    // Changing the retained payload through the legacy API keeps source identity.
    running
        .worker()
        .replace_with_config(project.clone(), config(PayloadMode::Waveform, 80))
        .unwrap();
    assert!(matches!(
        running.spectrum_status(Time::ZERO),
        SpectrumLookup::Failed(WorkerError::Level(LevelError::SpectrumUnavailable))
    ));
    running.worker().request(at_bucket_end(10), 70).unwrap();
    envelope_oracle::assert_window(
        &running.window(at_bucket_end(80)),
        &expected_second[79].window,
        "mode-only replacement retains source",
    );
    running
        .worker()
        .replace_with_config(project, settings)
        .unwrap();
    running.worker().request(at_bucket_end(10), 110).unwrap();
    oracle::assert_snapshot(
        &running.spectrum(at_bucket_end(120)),
        &expected_second[119],
        "spectrum restored with same source",
    );
    running.finish();
}

#[test]
fn invalid_explicit_or_preserved_source_keeps_published_data_mode_and_budget() {
    let fixture = Fixture::new(2);
    let (project, _, second) = project(&fixture);
    let missing = AnalysisSource::RootTrackPreMaster(TrackId(u64::MAX));
    assert!(matches!(
        LevelWorker::spawn_with_source(
            project.clone(),
            missing,
            config(PayloadMode::Peaks, 0),
            Arc::new(|| {})
        ),
        Err(WorkerError::Level(_))
    ));
    let running = Running::new(
        project.clone(),
        AnalysisSource::RootTrackPreMaster(second),
        config(PayloadMode::Waveform, 80),
    );
    let at = at_bucket_end(80);
    running.worker().request(at_bucket_end(10), 70).unwrap();
    let before = running.window(at);
    near(
        running.peak(at).0,
        [0.21875, 0.109375],
        "populated source before invalid replace",
    );
    assert!(matches!(
        running.worker().replace_with_source(
            project.clone(),
            missing,
            config(PayloadMode::Spectrum, 120)
        ),
        Err(WorkerError::Level(_))
    ));

    // The preserved target exists only in a child now, which is not root identity.
    let mut child_only = support::wrap((*project).clone());
    child_only
        .timeline
        .tracks
        .retain(|track| track.id != second);
    let child_only = Arc::new(child_only);
    assert!(matches!(
        running.worker().replace(child_only.clone()),
        Err(WorkerError::Level(_))
    ));
    assert!(matches!(
        running
            .worker()
            .replace_with_config(child_only, config(PayloadMode::Spectrum, 120)),
        Err(WorkerError::Level(_))
    ));
    envelope_oracle::assert_window(
        &running.window(at),
        &before,
        "invalid replacements retain prefix",
    );
    assert!(matches!(
        running.spectrum_status(Time::ZERO),
        SpectrumLookup::Failed(WorkerError::Level(LevelError::SpectrumUnavailable))
    ));
    assert!(matches!(
        running.worker().request(at_bucket_end(81), 0),
        Err(WorkerError::Level(LevelError::CacheLimit {
            requested: 81,
            limit: 80
        }))
    ));
    running.worker().request(at_bucket_end(10), 0).unwrap();
    near(
        running.peak(at_bucket_end(10)).0,
        [0.03125, 0.0078125],
        "valid demand remains usable",
    );
    running.worker().replace(project).unwrap();
    running.worker().request(at_bucket_end(10), 70).unwrap();
    envelope_oracle::assert_window(
        &running.window(at),
        &before,
        "later valid replace keeps source",
    );
    running.finish();
}
