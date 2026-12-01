use super::*;

#[test]
fn cached_projections_share_complete_history_and_spectrum_warmup_is_not_pending() {
    let fixture = Fixture::new(2);
    let (project, first, _) = routed(&fixture, PayloadMode::Spectrum);
    let owner = manifest(project);
    let mut evaluator = ScopedEvaluator::new(owner.clone(), key(first.0)).unwrap();
    let zero = request(&owner, first.1, 0);
    assert_eq!(
        evaluator.cached(&zero).unwrap(),
        Some(StereoPeak::default())
    );
    assert_eq!(
        evaluator.cached_envelope(&zero).unwrap(),
        Some(StereoEnvelope::default())
    );
    assert!(
        evaluator.cached_window(&zero).unwrap().unwrap()
            == [StereoEnvelope::default(); WINDOW_BUCKETS]
    );
    let startup = evaluator.cached_spectrum(&zero).unwrap().unwrap();
    assert!(startup.window == [StereoEnvelope::default(); WINDOW_BUCKETS]);
    assert!(startup.bands.is_none());
    let four = request(&owner, first.1, 4);
    let five = request(&owner, first.1, 5);
    assert!(evaluator.cached(&four).unwrap().is_none());
    assert!(evaluator.cached_envelope(&four).unwrap().is_none());
    assert!(evaluator.cached_window(&four).unwrap().is_none());
    assert!(evaluator.cached_spectrum(&four).unwrap().is_none());
    let warmup = evaluator.evaluate_spectrum(&four, || false).unwrap();
    assert!(warmup.bands.is_none());
    near(
        warmup.window.last().unwrap().peak().0,
        [0.0625, 0.015625],
        "actual warmup envelope",
    );
    assert!(evaluator.cached_spectrum(&five).unwrap().is_none());
    let published = evaluator.evaluate_spectrum(&five, || false).unwrap();
    assert!(published.bands.is_some());
    assert!(evaluator.cached_spectrum(&five).unwrap().unwrap() == published);
    assert!(evaluator.cached_window(&five).unwrap().unwrap() == published.window);
    assert_eq!(
        evaluator.cached_envelope(&five).unwrap(),
        published.window.last().copied()
    );
    assert_eq!(
        evaluator.cached(&five).unwrap(),
        Some(published.window.last().unwrap().peak())
    );
    assert!(evaluator.cached_spectrum(&four).unwrap().unwrap() == warmup);
    assert_eq!(evaluator.completed_buckets(), 5);
    drop(evaluator);
}

#[test]
fn payload_type_errors_are_exact_and_do_not_cancel_or_poison_valid_peak_history() {
    let fixture = Fixture::new(2);
    let (project, first, _) = routed(&fixture, PayloadMode::Peaks);
    let owner = manifest(project);
    let mut evaluator = ScopedEvaluator::new(owner.clone(), key(first.0)).unwrap();
    let at = request(&owner, first.1, 10);
    let calls = Cell::new(0);
    let stop = || {
        calls.set(calls.get() + 1);
        true
    };
    assert!(matches!(
        evaluator.evaluate_window(&at, stop),
        Err(ExecutionError::Analysis(LevelError::WaveformUnavailable))
    ));
    assert!(matches!(
        evaluator.evaluate_spectrum(&at, stop),
        Err(ExecutionError::Analysis(LevelError::SpectrumUnavailable))
    ));
    assert_eq!(calls.get(), 0);
    assert_eq!(evaluator.completed_buckets(), 0);
    assert!(!evaluator.is_interrupted());
    assert!(evaluator.cached_envelope(&at).unwrap().is_none());
    assert!(evaluator.cached_window(&at).unwrap().is_none());
    assert!(evaluator.cached_spectrum(&at).unwrap().is_none());
    near(
        evaluator.evaluate(&at, || false).unwrap().0,
        [0.0625, 0.015625],
        "valid peak after type rejection",
    );
    drop(evaluator);
}
