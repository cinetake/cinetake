use super::*;

#[test]
fn single_composition_and_local_sources_preserve_every_legacy_capacity() {
    for (mode, bytes, legacy) in [
        (PayloadMode::Peaks, PEAK_BYTES, MAX_BUCKETS),
        (PayloadMode::Waveform, WAVE_BYTES, MAX_ENVELOPE_BUCKETS),
        (PayloadMode::Spectrum, SPECTRUM_BYTES, MAX_SPECTRUM_BUCKETS),
    ] {
        assert_eq!(
            mode.bucket_bytes(),
            bytes,
            "independent retained representation size"
        );
        assert_eq!(legacy, MAX_CACHE_BYTES / bytes);
        for local in [false, true] {
            let (mut project, ids) = locals(if local {
                std::slice::from_ref(&mode)
            } else {
                &[]
            });
            let clip = if local {
                ids[0].1
            } else {
                insert(&mut project, mode, AudioVisualizerSource::Composition)
            };
            let project = Arc::new(project);
            let manifest = ScopeManifest::new(project.clone(), ScopeLimits::default()).unwrap();
            assert!(Arc::ptr_eq(manifest.project(), &project));
            let [entry] = manifest.sources() else {
                panic!("exactly one source")
            };
            assert_eq!(entry.config.mode, mode);
            assert_eq!(entry.config.max_buckets, legacy);
            entry.config.validate().unwrap();
            if local {
                assert!(
                    matches!(&entry.key, SourceKey::LocalTrack { scope, track } if scope.is_empty() && *track == ids[0].0)
                );
            } else {
                assert!(matches!(&entry.key, SourceKey::Composition));
            }
            assert_eq!(manifest.retained_bytes(), legacy * bytes);
            assert_eq!(count(&manifest, clip, legacy as u64), legacy as u64);
            assert_over(&manifest, clip, legacy as u64 + 1, legacy);
        }
    }
}

#[test]
fn mixed_modes_share_a_common_horizon_using_actual_payload_bytes() {
    let cases = [
        (
            vec![PayloadMode::Peaks, PayloadMode::Spectrum],
            441_505,
            152,
        ),
        (
            vec![
                PayloadMode::Peaks,
                PayloadMode::Waveform,
                PayloadMode::Spectrum,
            ],
            399_457,
            168,
        ),
        (
            {
                let mut modes = vec![PayloadMode::Peaks; 15];
                modes.push(PayloadMode::Spectrum);
                modes
            },
            254_200,
            264,
        ),
        (vec![PayloadMode::Spectrum; 16], 29_127, 2_304),
    ];
    for (modes, expected, bytes_per_bucket) in cases {
        let (project, ids) = locals(&modes);
        let manifest = ScopeManifest::new(Arc::new(project), ScopeLimits::default()).unwrap();
        assert_eq!(manifest.sources().len(), modes.len());
        for (source, clip) in ids {
            let entry = manifest.sources().iter().find(|entry| {
                matches!(&entry.key, SourceKey::LocalTrack { scope, track } if scope.is_empty() && *track == source)
            }).expect("each independent source is admitted");
            assert_eq!(entry.config.max_buckets, expected);
            entry.config.validate().unwrap();
            assert_eq!(count(&manifest, clip, expected as u64), expected as u64);
        }
        assert_eq!(manifest.retained_bytes(), expected * bytes_per_bucket);
        assert!(manifest.retained_bytes() <= MAX_CACHE_BYTES);
        assert!((expected + 1) * bytes_per_bucket > MAX_CACHE_BYTES);
    }
}

#[test]
fn source_deduplication_and_strongest_mode_precede_count_and_byte_admission() {
    for modes in [
        [
            PayloadMode::Peaks,
            PayloadMode::Waveform,
            PayloadMode::Spectrum,
        ],
        [
            PayloadMode::Spectrum,
            PayloadMode::Peaks,
            PayloadMode::Waveform,
        ],
        [
            PayloadMode::Waveform,
            PayloadMode::Spectrum,
            PayloadMode::Peaks,
        ],
    ] {
        for local in [false, true] {
            let mut project = Project::default();
            let source = if local {
                AudioVisualizerSource::TrackPreMaster(project.timeline.tracks[0].id)
            } else {
                AudioVisualizerSource::Composition
            };
            let mut clips = Vec::new();
            for _ in 0..8 {
                for mode in modes {
                    clips.push(insert(&mut project, mode, source));
                }
            }
            // Hidden declarations still participate in promotion and admission.
            for track in &mut project.timeline.tracks {
                track.hidden = true;
            }
            project.timeline.validate().unwrap();
            let mut limits = limits(9 * SPECTRUM_BYTES + 143, MAX_CACHE_BYTES);
            limits.max_sources = 1;
            let manifest = ScopeManifest::new(Arc::new(project), limits).unwrap();
            let [entry] = manifest.sources() else {
                panic!("duplicate annotations are one source")
            };
            assert_eq!(entry.config.mode, PayloadMode::Spectrum);
            assert_eq!(entry.config.max_buckets, 9);
            assert_eq!(manifest.retained_bytes(), 9 * SPECTRUM_BYTES);
            // Requesting hidden annotations is covered by the separate clock/
            // availability tests; this assertion is about conservative admission.
            assert_eq!(clips.len(), 24);
        }
    }
}

#[test]
fn smaller_evaluator_or_mirror_limit_controls_the_same_configs() {
    let (project, ids) = locals(&[PayloadMode::Peaks, PayloadMode::Spectrum]);
    for (evaluator, mirror, expected) in [
        (3_040, 1_520, 10),
        (1_520, 3_040, 10),
        (1_519, 3_040, 9),
        (3_040, 1_519, 9),
    ] {
        let manifest =
            ScopeManifest::new(Arc::new(project.clone()), limits(evaluator, mirror)).unwrap();
        assert_eq!(manifest.retained_bytes(), expected * 152);
        assert!(manifest.retained_bytes() <= evaluator);
        assert!(manifest.retained_bytes() <= mirror);
        for entry in manifest.sources() {
            assert_eq!(entry.config.max_buckets, expected);
        }
        for &(_, clip) in &ids {
            assert_eq!(count(&manifest, clip, expected as u64), expected as u64);
            assert_over(&manifest, clip, expected as u64 + 1, expected);
        }
    }
}

#[test]
fn source_count_caps_apply_to_distinct_declared_keys_without_duplicate_ids() {
    for (limit, count_sources) in [(0, 1), (1, 2), (16, 17)] {
        let (project, _) = locals(&vec![PayloadMode::Peaks; count_sources]);
        let result = ScopeManifest::new(
            Arc::new(project),
            ScopeLimits {
                max_sources: limit,
                ..Default::default()
            },
        );
        assert!(
            matches!(result, Err(ScopeError::SourceLimit { requested, limit: actual }) if requested == limit + 1 && actual == limit)
        );
    }
    let (project, _) = locals(&[PayloadMode::Peaks; 16]);
    let manifest = ScopeManifest::new(Arc::new(project), ScopeLimits::default()).unwrap();
    assert_eq!(manifest.sources().len(), 16);
    assert!(manifest.retained_bytes() <= MAX_CACHE_BYTES);
}

#[test]
fn empty_and_unbound_only_projects_need_no_source_or_payload_budget() {
    let mut project = Project::default();
    for with_unbound in [false, true] {
        let clip = with_unbound.then(|| {
            insert(
                &mut project,
                PayloadMode::Spectrum,
                AudioVisualizerSource::Unbound,
            )
        });
        let manifest = ScopeManifest::new(
            Arc::new(project.clone()),
            ScopeLimits {
                max_sources: 0,
                evaluator_bytes: 0,
                mirror_bytes: 0,
            },
        )
        .unwrap();
        assert!(manifest.sources().is_empty());
        assert_eq!(manifest.retained_bytes(), 0);
        if let Some(clip) = clip {
            assert!(matches!(
                manifest.request(&[], clip, Time::from_seconds(1.0)),
                Ok(ScopedRequest::Unbound)
            ));
        }
    }
}
