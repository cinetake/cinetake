use super::*;

fn simple(fixture: &Fixture, mode: PayloadMode) -> (Project, Vec<ClipId>, TrackId, ClipId) {
    let mut local = fixture.project();
    local.timeline.tracks[0].volume = 0.5;
    local.timeline.tracks[0].clips[0].audio.volume.value = 0.5;
    let track = local.timeline.tracks[0].id;
    let annotation = insert(
        &mut local,
        mode,
        AudioVisualizerSource::TrackPreMaster(track),
    );
    let mut root = support::wrap(local);
    root.timeline.tracks[0].volume = 0.125;
    let scope = vec![root.timeline.tracks[0].clips[0].id];
    (root, scope, track, annotation)
}

#[test]
fn actual_scoped_payload_uses_admitted_mode_and_smallest_history_cap() {
    let fixture = Fixture::new(2);
    for (mode, bytes) in MODES.into_iter().zip([8, 16, 144]) {
        let (root, scope, track, annotation) = simple(&fixture, mode);
        let manifest = Arc::new(
            ScopeManifest::new(
                Arc::new(root),
                ScopeLimits {
                    evaluator_bytes: 9 * bytes,
                    mirror_bytes: 5 * bytes + bytes - 1,
                    ..ScopeLimits::default()
                },
            )
            .unwrap(),
        );
        assert_eq!(
            manifest.sources()[0].config,
            AnalysisConfig {
                mode,
                max_buckets: 5,
            }
        );
        let mut evaluator = ScopedEvaluator::new(
            manifest.clone(),
            SourceKey::LocalTrack {
                scope: scope.clone(),
                track,
            },
        )
        .unwrap();
        let last = request(&manifest, &scope, annotation, 5);
        assert_eq!(evaluator.cached(&last).unwrap(), None);
        assert_eq!(evaluator.cached_window(&last).unwrap(), None);
        assert_eq!(evaluator.cached_spectrum(&last).unwrap(), None);
        if mode == PayloadMode::Peaks {
            assert_eq!(
                evaluator.evaluate_window(&last, || false),
                Err(ExecutionError::Analysis(LevelError::WaveformUnavailable))
            );
        }
        if mode != PayloadMode::Spectrum {
            assert_eq!(
                evaluator.evaluate_spectrum(&last, || false),
                Err(ExecutionError::Analysis(LevelError::SpectrumUnavailable))
            );
        }
        assert_eq!(evaluator.completed_buckets(), 0);
        near(
            evaluator.evaluate(&last, || false).unwrap().0,
            [0.03125, 0.0078125],
            "independent local clip and track gain sentinel",
        );
        assert_eq!(evaluator.completed_buckets(), 5);
        if mode.supports_waveform() {
            let window = evaluator.evaluate_window(&last, || false).unwrap();
            near(
                window[99].min,
                [-0.03125, -0.0078125],
                "signed local minimum",
            );
            near(window[99].max, [0.03125, 0.0078125], "signed local maximum");
        }
        if mode == PayloadMode::Spectrum {
            let early = request(&manifest, &scope, annotation, 4);
            assert_eq!(
                evaluator.cached_spectrum(&early).unwrap().unwrap().bands,
                None
            );
            let bands = evaluator
                .evaluate_spectrum(&last, || false)
                .unwrap()
                .bands
                .unwrap();
            assert!(bands.0.iter().flatten().any(|&value| value > 0));
        }
        assert!(matches!(
            manifest.request(&scope, annotation, at_bucket_end(6)),
            Err(ScopeError::BudgetExceeded {
                requested: 6,
                limit: 5
            })
        ));
        assert_eq!(evaluator.completed_buckets(), 5);
        let first = request(&manifest, &scope, annotation, 1);
        near(
            evaluator.cached(&first).unwrap().unwrap().0,
            [0.03125, 0.0078125],
            "over-budget admission cannot invalidate an existing prefix",
        );
        assert!(!evaluator.is_interrupted());
    }
}

#[test]
fn zero_budget_scoped_sources_keep_only_known_startup_without_advancing() {
    let fixture = Fixture::new(2);
    for mode in MODES {
        let (root, scope, track, annotation) = simple(&fixture, mode);
        let manifest = Arc::new(ScopeManifest::new(Arc::new(root), limits(0)).unwrap());
        let mut evaluator = ScopedEvaluator::new(
            manifest.clone(),
            SourceKey::LocalTrack {
                scope: scope.clone(),
                track,
            },
        )
        .unwrap();
        for at in [Time::ZERO, Time::from_millis(9)] {
            let ScopedRequest::Source(request) = manifest.request(&scope, annotation, at).unwrap()
            else {
                panic!("bound source must resolve before the first completed bucket")
            };
            assert_eq!(request.source().config.max_buckets, 0);
            assert_eq!(
                evaluator.evaluate(&request, || false),
                Ok(StereoPeak::default())
            );
            if mode.supports_waveform() {
                assert_eq!(
                    evaluator.evaluate_window(&request, || false).unwrap(),
                    [StereoEnvelope::default(); WINDOW_BUCKETS]
                );
            }
            if mode == PayloadMode::Spectrum {
                assert_eq!(
                    evaluator.evaluate_spectrum(&request, || false).unwrap(),
                    SpectrumSnapshot {
                        window: [StereoEnvelope::default(); WINDOW_BUCKETS],
                        bands: None,
                    }
                );
            }
        }
        assert!(matches!(
            manifest.request(&scope, annotation, at_bucket_end(1)),
            Err(ScopeError::BudgetExceeded {
                requested: 1,
                limit: 0
            })
        ));
        assert_eq!(evaluator.completed_buckets(), 0);
        assert!(!evaluator.is_interrupted());
    }
}
