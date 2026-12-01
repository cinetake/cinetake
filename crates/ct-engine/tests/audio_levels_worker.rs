//! Public async worker behavior with owned generated PCM and real mixing history.

use std::sync::Arc;

use ct_engine::audio_levels::worker::{LevelWorker, Lookup, WorkerError};
use ct_engine::audio_levels::{LevelError, LevelEvaluator, MAX_BUCKETS};
use ct_model::audio::Compressor;
use ct_model::{Project, Time};

#[path = "audio_levels_worker/driver.rs"]
mod driver;
#[path = "audio_levels_integration/support.rs"]
mod support;

use driver::Running;
use support::{BUCKET, Fixture, RATE, at_bucket_end, near, peaks, reference_pcm, wrap};

fn stateful(mut project: Project) -> Project {
    project.timeline.tracks[0].clips[0].audio.effects.compressor = Some(Compressor {
        threshold_db: -18.0,
        ratio: 10.0,
        attack_ms: 1.0,
        release_ms: 1800.0,
        makeup_db: 0.0,
        knee_db: 0.0,
    });
    let mut project = wrap(project);
    project.timeline.tracks[0].volume = 0.5;
    project.timeline.validate().unwrap();
    project.validate_media_references().unwrap();
    project
}

#[test]
fn public_worker_preserves_processed_prefix_and_prefetches_exact_playback_buckets() {
    let fixture = Fixture::new(2);
    let project = Arc::new(stateful(fixture.project()));
    let reference = peaks(&reference_pcm(project.clone(), 0, 2 * RATE as usize, 137));
    let fresh_seek = peaks(&reference_pcm(project.clone(), 99 * BUCKET, BUCKET, 137))[0];
    assert!(
        (reference[99][0] - fresh_seek[0]).abs() > 0.005,
        "the generated compressor fixture must expose a lost prefix"
    );
    let mut synchronous = LevelEvaluator::new(project.clone(), 200).unwrap();
    synchronous.evaluate(at_bucket_end(200), || false).unwrap();

    let running = Running::new(project, 200);
    assert_eq!(running.peak(Time::from_millis(-10)).0, [0.0; 2]);
    assert_eq!(running.peak(Time::from_millis(9)).0, [0.0; 2]);
    assert_eq!(running.worker().completed_buckets(), 0);

    // Demand only 0.1s; await the 0.6s horizon without requesting it. A worker
    // publishing only its last requested value cannot satisfy these lookups.
    running.worker().request(at_bucket_end(10), 50).unwrap();
    near(
        running.peak(at_bucket_end(60)).0,
        reference[59],
        "prefetch horizon",
    );
    assert_eq!(running.completed(60), 60);
    for count in [10, 13, 17, 23, 31, 40, 52, 60] {
        near(
            running.peak(at_bucket_end(count)).0,
            reference[count - 1],
            "moving current frame",
        );
    }

    running.worker().request(at_bucket_end(100), 100).unwrap();
    running.peak(at_bucket_end(200));
    for count in 1..=200 {
        let time = at_bucket_end(count);
        near(
            running.peak(time).0,
            synchronous.cached(time).unwrap().0,
            "async versus synchronous",
        );
        near(
            running.peak(time).0,
            reference[count - 1],
            "async versus 137-frame real mixer",
        );
    }
    running.worker().request(at_bucket_end(12), 0).unwrap();
    near(
        running.peak(at_bucket_end(12)).0,
        reference[11],
        "backward exact bucket",
    );
    near(
        running.peak(at_bucket_end(100)).0,
        reference[99],
        "retained compressor history",
    );
    assert_eq!(running.completed(200), 200);
    running.finish();
}

#[test]
fn replacing_a_populated_generation_never_exposes_its_old_known_amplitude() {
    let fixture = Fixture::new(2);
    let project = fixture.project();
    let running = Running::new(Arc::new(project.clone()), 200);
    let at = at_bucket_end(10);
    running.worker().request(at, 50).unwrap();
    running.peak(at_bucket_end(60));
    near(running.peak(at).0, [0.125, 0.03125], "original generation");

    let mut quiet = project.clone();
    quiet.timeline.tracks[0].volume = 0.25;
    running.worker().replace(Arc::new(quiet)).unwrap();
    // The worker may already have finished new work. Either Pending or a new
    // generation's correct value is valid; an old Ready value is never valid.
    match running.worker().lookup(at) {
        Lookup::Ready(peak) => near(peak.0, [0.03125, 0.0078125], "immediate replacement"),
        Lookup::Pending => {}
        Lookup::Failed(error) => panic!("replacement failed: {error:?}"),
    }
    running.worker().request(at, 50).unwrap();
    near(running.peak(at).0, [0.03125, 0.0078125], "quiet generation");
    near(
        running.peak(at_bucket_end(60)).0,
        [0.21875, 0.109375],
        "quiet prefetched generation",
    );

    let mut muted = project;
    muted.timeline.tracks[0].muted = true;
    running.worker().replace(Arc::new(muted)).unwrap();
    running.worker().request(at_bucket_end(80), 50).unwrap();
    assert_eq!(running.peak(at_bucket_end(130)).0, [0.0; 2]);
    assert_eq!(running.peak(at).0, [0.0; 2]);
    running.finish();
}

#[test]
fn invalid_requests_preserve_known_peaks_and_the_same_budget_limits_prefetch_and_replacement() {
    let fixture = Fixture::new(2);
    let project = fixture.project();
    // Cross one full page and a short final page without reserving a full tail.
    let running = Running::new(Arc::new(project.clone()), 80);
    running
        .worker()
        .request(at_bucket_end(10), usize::MAX)
        .unwrap();
    near(
        running.peak(at_bucket_end(80)).0,
        [0.875, 0.4375],
        "prefetch clamped to budget",
    );
    assert_eq!(running.completed(80), 80);
    assert!(matches!(
        running.worker().request(at_bucket_end(81), 0),
        Err(WorkerError::Level(LevelError::CacheLimit {
            requested: 81,
            limit: 80
        }))
    ));
    assert!(matches!(
        running.worker().lookup(at_bucket_end(81)),
        Lookup::Failed(WorkerError::Level(LevelError::CacheLimit {
            requested: 81,
            limit: 80
        }))
    ));
    near(
        running.peak(at_bucket_end(10)).0,
        [0.125, 0.03125],
        "valid prefix after invalid request",
    );
    running.worker().request(at_bucket_end(20), 0).unwrap();
    near(
        running.peak(at_bucket_end(20)).0,
        [0.125, 0.03125],
        "valid demand resumes",
    );
    assert_eq!(running.completed(80), 80);

    let mut replacement = project;
    replacement.timeline.tracks[0].volume = 0.5;
    running.worker().replace(Arc::new(replacement)).unwrap();
    running
        .worker()
        .request(at_bucket_end(10), usize::MAX)
        .unwrap();
    near(
        running.peak(at_bucket_end(80)).0,
        [0.4375, 0.21875],
        "replacement uses same cap",
    );
    assert_eq!(running.completed(80), 80);
    assert!(matches!(
        running.worker().request(at_bucket_end(81), 0),
        Err(WorkerError::Level(LevelError::CacheLimit {
            requested: 81,
            limit: 80
        }))
    ));
    running.finish();
}

#[test]
fn invalid_constructor_budget_is_reported_and_zero_budget_still_represents_known_silence() {
    let project = Arc::new(Project::default());
    let invalid = LevelWorker::spawn(project.clone(), MAX_BUCKETS + 1, Arc::new(|| {}));
    assert!(matches!(
        invalid,
        Err(WorkerError::Level(LevelError::InvalidBudget))
    ));
    let running = Running::new(project, 0);
    assert_eq!(running.peak(Time::ZERO).0, [0.0; 2]);
    running.worker().request(Time::ZERO, usize::MAX).unwrap();
    assert!(matches!(
        running.worker().request(at_bucket_end(1), 0),
        Err(WorkerError::Level(LevelError::CacheLimit {
            requested: 1,
            limit: 0
        }))
    ));
    assert_eq!(running.worker().completed_buckets(), 0);
    running.finish();
}
