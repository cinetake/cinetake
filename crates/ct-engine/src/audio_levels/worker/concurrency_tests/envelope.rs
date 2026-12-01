//! Signed windows must never combine publications from two held generations.
use super::*;
use fixture::{envelope, window};

#[test]
fn held_waveform_replacement_coalesces_modes_and_rejects_old_windows_errors_and_panics() {
    for outcome in [Outcome::Complete, Outcome::Error, Outcome::Panic] {
        let old = Arc::new(Gate::default());
        let cleanup = Arc::new(Gate::default());
        let latest = Arc::new(Gate::default());
        let mut old_plan = Plan::new([
            Action::immediate(Outcome::Complete),
            Action::held(&old, outcome),
        ]);
        old_plan.drop_gate = Some(cleanup.clone());
        let h = Harness::with_config(
            1,
            AnalysisConfig {
                mode: PayloadMode::Waveform,
                max_buckets: 180,
            },
            [
                (1, old_plan),
                (3, Plan::new([Action::held(&latest, Outcome::Complete)])),
            ],
            vec![old.clone(), cleanup.clone(), latest.clone()],
        );
        let warm_request = h.worker().request(time(100), 0);
        let warm = h.observer.window_until(h.worker(), time(100), |value| {
            matches!(value, EnvelopeLookup::Ready(_))
        });
        let forward = h.worker().request(time(140), 0);
        let old_entered = h.observer.until(|events| {
            events
                .iter()
                .any(|event| matches!(event, Event::Entered(1, 100, 140)))
        });
        let peaks = AnalysisConfig {
            mode: PayloadMode::Peaks,
            max_buckets: 32,
        };
        let signed = AnalysisConfig {
            mode: PayloadMode::Waveform,
            max_buckets: 80,
        };
        let replace2 = h.worker().replace_with_config(project(2), peaks);
        let no_waveform = h.worker().lookup_window(Time::ZERO);
        let replace3 = h.worker().replace_with_config(project(3), signed);
        let latest_request = h.worker().request(time(65), 15);
        let no_old_budget = h.worker().lookup_window(time(100));
        let invalidated = h.worker().lookup_window(time(65));
        old.release();
        let cleanup_entered = h.observer.until(|events| {
            events
                .iter()
                .any(|event| matches!(event, Event::Dropping(1, _)))
        });
        let no_new_before_cleanup = h
            .observer
            .no_extra_creation_for(Duration::from_millis(150), 1);
        cleanup.release();
        let latest_entered = h.observer.until(|events| {
            events
                .iter()
                .any(|event| matches!(event, Event::Entered(3, 0, 80)))
        });
        let during_latest = h.worker().lookup_window(time(65));
        latest.release();
        let ready = h.observer.window_until(h.worker(), time(80), |value| {
            matches!(value, EnvelopeLookup::Ready(_))
        });
        let backward = h.observer.window_until(h.worker(), time(20), |value| {
            matches!(value, EnvelopeLookup::Ready(_))
        });
        let derived = h.observer.lookup_until(h.worker(), time(80), |value| {
            matches!(value, Lookup::Ready(_))
        });
        let (events, timed_out, max_active) = h.finish();

        assert!(
            !timed_out && old_entered && cleanup_entered && no_new_before_cleanup && latest_entered
        );
        assert!(
            warm_request.is_ok()
                && forward.is_ok()
                && replace2.is_ok()
                && replace3.is_ok()
                && latest_request.is_ok()
        );
        assert_eq!(warm, EnvelopeLookup::Ready(window(1, 100)));
        assert_eq!(
            no_waveform,
            EnvelopeLookup::Failed(LevelError::WaveformUnavailable.into())
        );
        assert_eq!(
            no_old_budget,
            EnvelopeLookup::Failed(
                LevelError::CacheLimit {
                    requested: 100,
                    limit: 80
                }
                .into()
            )
        );
        assert_eq!(invalidated, EnvelopeLookup::Pending);
        assert_eq!(
            during_latest,
            EnvelopeLookup::Pending,
            "late old {outcome:?} leaked into the new mode"
        );
        assert_eq!(ready, EnvelopeLookup::Ready(window(3, 80)));
        assert_eq!(backward, EnvelopeLookup::Ready(window(3, 20)));
        assert_eq!(derived, Lookup::Ready(envelope(3, 80).peak()));
        assert_eq!(max_active, 1);
        let born: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Created(id, thread) => Some((*id, *thread)),
                _ => None,
            })
            .collect();
        assert_eq!(born.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(
            born[0].1, born[1].1,
            "mode replacement spawned a second worker"
        );
        let configured: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Configured(id, config) => Some((*id, *config)),
                _ => None,
            })
            .collect();
        assert_eq!(
            configured,
            [
                (
                    1,
                    AnalysisConfig {
                        mode: PayloadMode::Waveform,
                        max_buckets: 180
                    }
                ),
                (3, signed)
            ]
        );
        let old_drop = events
            .iter()
            .position(|event| matches!(event, Event::Dropped(1)))
            .unwrap();
        let new_born = events
            .iter()
            .position(|event| matches!(event, Event::Created(3, _)))
            .unwrap();
        assert!(
            old_drop < new_born,
            "new evaluator preceded old worker cleanup"
        );
    }
}
