use super::*;

#[test]
fn batch_validation_is_atomic_including_foreign_empty_owner_and_duplicate_demands() {
    let owner = manifest(&[PayloadMode::Peaks; 2], 300);
    let next = Arc::new(
        ScopeManifest::new(
            owner.project().clone(),
            super::super::super::ScopeLimits {
                evaluator_bytes: 300 * 16,
                mirror_bytes: 300 * 16,
                ..Default::default()
            },
        )
        .unwrap(),
    );
    assert!(Arc::ptr_eq(owner.project(), next.project()));
    let h = Harness::new(owner.clone(), true, None);
    h.worker
        .request_frame(&owner, &[request(&owner, 0, 200), request(&owner, 1, 2)], 7)
        .unwrap();
    let original = h.demand();
    for invalid in [
        [request(&owner, 0, 1), request(&next, 0, 3)],
        [request(&next, 0, 3), request(&owner, 0, 1)],
    ] {
        assert_eq!(
            h.worker.request_frame(&owner, &invalid, 0),
            Err(ScopedWorkerError::MismatchedRequest)
        );
        assert_eq!(
            h.demand(),
            original,
            "invalid suffix/prefix cannot partially replace demand"
        );
    }
    h.worker
        .request_frame(
            &owner,
            &[
                request(&owner, 0, 1),
                request(&owner, 1, 2),
                request(&owner, 0, 4),
            ],
            usize::MAX,
        )
        .unwrap();
    let folded = h.demand();
    assert_eq!(&folded[..2], &[Some((4, 300)), Some((2, 300))]);
    assert!(folded[2..].iter().all(Option::is_none));
    h.worker.replace(next.clone()).unwrap();
    h.worker
        .request_frame(&next, &[request(&next, 1, 3)], 2)
        .unwrap();
    let new_demand = h.demand();
    assert_eq!(
        h.worker.request_frame(&owner, &[], 0),
        Err(ScopedWorkerError::MismatchedRequest)
    );
    assert_eq!(
        h.demand(),
        new_demand,
        "stale empty frame cannot clear new generation work"
    );
    h.worker.request_frame(&next, &[], 0).unwrap();
    assert!(h.demand().iter().all(Option::is_none));
    h.finish();
}

#[test]
fn zero_lookup_checks_current_owner_and_payload_capability_without_source_construction() {
    let modes = [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ];
    let owner = manifest(&modes, 0);
    let next = Arc::new(
        ScopeManifest::new(
            owner.project().clone(),
            super::super::super::ScopeLimits {
                evaluator_bytes: 0,
                mirror_bytes: 0,
                ..Default::default()
            },
        )
        .unwrap(),
    );
    let h = Harness::new(owner.clone(), false, None);
    for (index, mode) in modes.into_iter().enumerate() {
        let zero = request(&owner, index, 0);
        assert_eq!(ready(|| h.worker.lookup(&zero)), StereoPeak::default());
        let waveform = settled(|| h.worker.lookup_window(&zero));
        if mode.supports_waveform() {
            assert!(
                matches!(waveform, ScopedLookup::Ready(value) if value == [StereoEnvelope::default(); WINDOW_BUCKETS])
            );
        } else {
            assert_eq!(
                waveform,
                ScopedLookup::Failed(
                    ExecutionError::Analysis(LevelError::WaveformUnavailable).into()
                )
            );
        }
        let spectrum = settled(|| h.worker.lookup_spectrum(&zero));
        if mode == PayloadMode::Spectrum {
            assert!(
                matches!(spectrum, ScopedLookup::Ready(value) if value == SpectrumSnapshot {
                    window: [StereoEnvelope::default(); WINDOW_BUCKETS], bands: None,
                })
            );
        } else {
            assert_eq!(
                spectrum,
                ScopedLookup::Failed(
                    ExecutionError::Analysis(LevelError::SpectrumUnavailable).into()
                )
            );
        }
    }
    h.worker.replace(next).unwrap();
    let foreign = request(&owner, 2, 0);
    assert_eq!(
        settled(|| h.worker.lookup(&foreign)),
        ScopedLookup::Failed(ScopedWorkerError::MismatchedRequest)
    );
    assert_eq!(
        settled(|| h.worker.lookup_window(&foreign)),
        ScopedLookup::Failed(ScopedWorkerError::MismatchedRequest)
    );
    assert_eq!(
        settled(|| h.worker.lookup_spectrum(&foreign)),
        ScopedLookup::Failed(ScopedWorkerError::MismatchedRequest)
    );
    h.finish();
    assert_eq!(h.factories(), vec![0; 3]);
}
