use super::*;

#[test]
fn valid_cancellation_is_terminal_but_the_committed_prefix_stays_readable() {
    let fixture = Fixture::new(2);
    let (project, first, second) = routed(&fixture, PayloadMode::Spectrum);
    let owner = manifest(project);
    let mut evaluator = ScopedEvaluator::new(owner.clone(), key(first.0)).unwrap();
    let early = request(&owner, first.1, 10);
    let later = request(&owner, first.1, 80);
    let prefix = evaluator.evaluate_spectrum(&early, || false).unwrap();
    let calls = Cell::new(0);
    let result = evaluator.evaluate_spectrum(&later, || {
        let count = calls.get() + 1;
        calls.set(count);
        count >= 4
    });
    assert!(matches!(
        result,
        Err(ExecutionError::Analysis(LevelError::Interrupted))
    ));
    assert!(calls.get() >= 4);
    assert!(evaluator.is_interrupted());
    let completed = evaluator.completed_buckets();
    assert!((10..80).contains(&completed));
    assert!(evaluator.cached_spectrum(&early).unwrap().unwrap() == prefix);
    assert!(evaluator.cached_window(&early).unwrap().unwrap() == prefix.window);
    assert_eq!(
        evaluator.cached_envelope(&early).unwrap(),
        prefix.window.last().copied()
    );
    assert_eq!(
        evaluator.cached(&early).unwrap(),
        Some(prefix.window.last().unwrap().peak())
    );
    assert!(evaluator.cached(&later).unwrap().is_none());
    assert!(evaluator.cached_spectrum(&later).unwrap().is_none());
    let foreign = request(&owner, second.1, 10);
    reject_all(&mut evaluator, &foreign);
    assert!(evaluator.is_interrupted());
    let repeated = Cell::new(0);
    assert!(matches!(
        evaluator.evaluate(&early, || {
            repeated.set(repeated.get() + 1);
            false
        }),
        Err(ExecutionError::Analysis(LevelError::Interrupted))
    ));
    assert_eq!(
        repeated.get(),
        0,
        "terminal failure precedes another callback or cached evaluate"
    );
    assert_eq!(evaluator.completed_buckets(), completed);
    drop(evaluator);
}

#[test]
fn first_nonfinite_mix_error_is_not_erased_by_later_cancellation_or_cached_requests() {
    let fixture = Fixture::new(2);
    let (project, first, _) = routed(&fixture, PayloadMode::Waveform);
    let mut project = project.as_ref().clone();
    // All input PCM and gains are finite. The quiet prefix remains finite, while
    // the later 0.875 section overflows only when the real gains are multiplied.
    project.timeline.tracks[0].volume = f32::MAX;
    project.timeline.tracks[0].clips[0].audio.volume.value = 2.0;
    project.timeline.validate().unwrap();
    let owner = manifest(Arc::new(project));
    let mut evaluator = ScopedEvaluator::new(owner.clone(), key(first.0)).unwrap();
    let early = request(&owner, first.1, 10);
    let later = request(&owner, first.1, 80);
    let prefix = evaluator.evaluate_window(&early, || false).unwrap();
    let peak = prefix.last().unwrap().peak().0;
    assert!(peak.into_iter().all(|sample| sample.is_finite()));
    near(
        peak.map(|sample| sample / f32::MAX),
        [0.25, 0.0625],
        "finite gain-overflow control prefix",
    );
    assert!(matches!(
        evaluator.evaluate_window(&later, || false),
        Err(ExecutionError::Analysis(LevelError::NonFiniteSamples))
    ));
    let completed = evaluator.completed_buckets();
    assert!((10..80).contains(&completed));
    assert!(
        !evaluator.is_interrupted(),
        "non-finite is a distinct terminal cause"
    );
    let calls = Cell::new(0);
    assert!(matches!(
        evaluator.evaluate(&later, || {
            calls.set(calls.get() + 1);
            true
        }),
        Err(ExecutionError::Analysis(LevelError::NonFiniteSamples))
    ));
    assert_eq!(calls.get(), 0);
    assert!(evaluator.cached_window(&early).unwrap().unwrap() == prefix);
    assert_eq!(evaluator.cached(&early).unwrap(), Some(StereoPeak(peak)));
    assert!(evaluator.cached_window(&later).unwrap().is_none());
    assert_eq!(evaluator.completed_buckets(), completed);
    drop(evaluator);
}
