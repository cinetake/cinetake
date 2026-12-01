use super::*;

#[test]
fn tiny_budgets_floor_to_complete_buckets_without_rounding_up() {
    for (mode, bytes) in [
        (PayloadMode::Peaks, PEAK_BYTES),
        (PayloadMode::Waveform, WAVE_BYTES),
        (PayloadMode::Spectrum, SPECTRUM_BYTES),
    ] {
        let (project, ids) = locals(&[mode]);
        for budget in [0, 7, 8, 15, 16, 143, 144, 145, 288, 289] {
            let cap = budget / bytes;
            let manifest =
                ScopeManifest::new(Arc::new(project.clone()), limits(budget, budget)).unwrap();
            assert_eq!(manifest.sources()[0].config.max_buckets, cap);
            assert_eq!(manifest.retained_bytes(), cap * bytes);
            assert_eq!(count(&manifest, ids[0].1, cap as u64), cap as u64);
            assert_over(&manifest, ids[0].1, cap as u64 + 1, cap);
        }
    }
}

#[test]
fn zero_budget_keeps_known_startup_but_rejects_the_first_complete_bucket() {
    let (project, ids) = locals(&[PayloadMode::Spectrum]);
    for settings in [
        limits(0, MAX_CACHE_BYTES),
        limits(MAX_CACHE_BYTES, 0),
        limits(0, 0),
    ] {
        let manifest = ScopeManifest::new(Arc::new(project.clone()), settings).unwrap();
        for frame in [0, 1, 479] {
            let time = Time::from_samples(frame, 48_000);
            let ScopedRequest::Source(source) = manifest.request(&[], ids[0].1, time).unwrap()
            else {
                panic!("known startup source")
            };
            assert_eq!(source.completed_buckets(), 0);
        }
        assert_over(&manifest, ids[0].1, 1, 0);
        assert_eq!(manifest.retained_bytes(), 0);
        assert_eq!(
            count(&manifest, ids[0].1, 0),
            0,
            "a rejected request does not poison metadata"
        );
    }
}

#[test]
fn invalid_limits_and_missing_sources_are_not_hidden_by_zero_budgets() {
    let (project, _) = locals(&[PayloadMode::Peaks]);
    for limits in [
        ScopeLimits {
            max_sources: 17,
            ..Default::default()
        },
        ScopeLimits {
            max_sources: usize::MAX,
            ..Default::default()
        },
        limits(MAX_CACHE_BYTES + 1, 0),
        limits(0, MAX_CACHE_BYTES + 1),
        limits(usize::MAX, usize::MAX),
    ] {
        assert!(matches!(limits.validate(), Err(ScopeError::InvalidLimits)));
        assert!(matches!(
            ScopeManifest::new(Arc::new(project.clone()), limits),
            Err(ScopeError::InvalidLimits)
        ));
    }
    let mut malformed = Project::default();
    insert(
        &mut malformed,
        PayloadMode::Peaks,
        AudioVisualizerSource::TrackPreMaster(TrackId(u64::MAX)),
    );
    assert!(malformed.timeline.validate().is_err());
    assert!(
        ScopeManifest::new(Arc::new(malformed), limits(0, 0)).is_err(),
        "zero capacity must not bypass source identity validation"
    );
}

#[test]
fn rejected_proposal_and_mode_upgrade_leave_the_accepted_manifest_unchanged() {
    let (project, ids) = locals(&[PayloadMode::Peaks]);
    let project = Arc::new(project);
    let accepted = ScopeManifest::new(project.clone(), ScopeLimits::default()).unwrap();
    let original = serde_json::to_string(project.as_ref()).unwrap();
    let before = accepted
        .sources()
        .iter()
        .map(|entry| (entry.key.clone(), entry.config))
        .collect::<Vec<_>>();

    let rejected = ScopeManifest::new(
        project.clone(),
        ScopeLimits {
            max_sources: 0,
            ..Default::default()
        },
    );
    assert!(matches!(
        rejected,
        Err(ScopeError::SourceLimit {
            requested: 1,
            limit: 0
        })
    ));
    let mut upgraded = project.as_ref().clone();
    insert(
        &mut upgraded,
        PayloadMode::Spectrum,
        AudioVisualizerSource::TrackPreMaster(ids[0].0),
    );
    let newer = ScopeManifest::new(Arc::new(upgraded), ScopeLimits::default()).unwrap();
    assert_eq!(newer.sources()[0].config.mode, PayloadMode::Spectrum);
    assert_eq!(newer.sources()[0].config.max_buckets, MAX_SPECTRUM_BUCKETS);

    assert!(Arc::ptr_eq(accepted.project(), &project));
    assert_eq!(
        serde_json::to_string(accepted.project().as_ref()).unwrap(),
        original
    );
    assert_eq!(
        accepted
            .sources()
            .iter()
            .map(|entry| (entry.key.clone(), entry.config))
            .collect::<Vec<_>>(),
        before
    );
    assert_eq!(accepted.retained_bytes(), MAX_BUCKETS * PEAK_BYTES);
    assert_eq!(
        count(&accepted, ids[0].1, MAX_BUCKETS as u64),
        MAX_BUCKETS as u64
    );
}
