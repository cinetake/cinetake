use super::*;

#[test]
fn nested_fractional_mapping_drives_local_buckets_warmup_and_backward_reads() {
    let fixture = Fixture::new(2);
    let mut owner = fixture.project();
    let file = owner.media[0].path.clone();
    let target = owner.timeline.tracks[0].id;
    let annotation = add_visual(
        &mut owner.timeline,
        1,
        PayloadMode::Spectrum,
        Binding::TrackPreMaster(target),
    );
    let expected = oracle::expected(&bus_pcm(Arc::new(owner.clone()), target, 120));
    let mut middle = Timeline::with_tracks(1);
    let inner = add_group(&mut middle, 0, owner.timeline, [400, 4_400, 100], 0.25);
    let mut root = fixture.project();
    root.timeline = Timeline::with_tracks(1);
    let outer = add_group(&mut root.timeline, 0, middle, [2_000, 2_000, 400], 2.0);
    root.timeline.validate().unwrap();
    let scope = [outer, inner];
    let manifest = Arc::new(ScopeManifest::new(Arc::new(root), ScopeLimits::default()).unwrap());
    let mut evaluator = ScopedEvaluator::new(manifest.clone(), local(&scope, target)).unwrap();
    // Each stage is independent: 0.1 + ((0.4 + 2*(outer-2)) - 0.4)/4.
    // Late-first work must still begin at local zero. Subsequent requests go back.
    for (outer_ms, local_ms) in [
        (3_800, 1_000),
        (1_810, 5),
        (1_820, 10),
        (1_880, 40),
        (1_900, 50),
        (2_000, 100),
        (2_001, 100),
        (1_800, 0),
    ] {
        let request = source(&manifest, &scope, annotation, Time::from_millis(outer_ms));
        let exact_local = if outer_ms == 2_001 {
            Time::from_millis(100) + Time::from_rational(1, 1, 2_000)
        } else {
            Time::from_millis(local_ms)
        };
        assert_eq!(request.time(), exact_local);
        assert_eq!(request.completed_buckets(), local_ms as u64 / 10);
        let wanted = if local_ms < 10 {
            SpectrumSnapshot {
                window: [StereoEnvelope::default(); WINDOW_BUCKETS],
                bands: None,
            }
        } else {
            expected[local_ms as usize / 10 - 1]
        };
        assert_summary(&mut evaluator, &request, PayloadMode::Spectrum, &wanted);
    }
    assert_eq!(evaluator.completed_buckets(), 100);
    let inside = source(
        &manifest,
        &scope,
        annotation,
        Time::from_millis(3_820) - Time(1),
    );
    assert_eq!(inside.completed_buckets(), 100);
    assert!(evaluator.cached_spectrum(&inside).unwrap().is_some());
    let future = source(&manifest, &scope, annotation, Time::from_millis(3_820));
    assert_eq!(future.completed_buckets(), 101);
    assert_eq!(evaluator.cached_spectrum(&future).unwrap(), None);
    drop(evaluator);
    cleanup(fixture, &file);
}
