//! The real coordinator keeps one evaluator across coalesced spectrum modes.
use super::*;
use fixture::{envelope, spectrum, window};

#[test]
fn held_spectrum_replacement_rejects_old_combined_signals_and_waits_for_cleanup() {
    for outcome in [Outcome::Complete, Outcome::Error, Outcome::Panic] {
        let old = Arc::new(Gate::default());
        let cleanup = Arc::new(Gate::default());
        let latest = Arc::new(Gate::default());
        let mut old_plan = Plan::new([
            Action::immediate(Outcome::Complete),
            Action::held(&old, outcome),
        ]);
        old_plan.drop_gate = Some(cleanup.clone());
        let config = AnalysisConfig {
            mode: PayloadMode::Spectrum,
            max_buckets: 180,
        };
        let h = Harness::with_config(
            1,
            config,
            [
                (1, old_plan),
                (3, Plan::new([Action::held(&latest, Outcome::Complete)])),
            ],
            vec![old.clone(), cleanup.clone(), latest.clone()],
        );
        let warm_request = h.worker().request(time(100), 0);
        let warm = h.observer.spectrum_until(h.worker(), time(100), |value| {
            matches!(value, SpectrumLookup::Ready(_))
        });
        let forward = h.worker().request(time(140), 0);
        let old_entered = h.observer.until(|events| {
            events
                .iter()
                .any(|event| matches!(event, Event::Entered(1, 100, 140)))
        });
        let waveform = AnalysisConfig {
            mode: PayloadMode::Waveform,
            max_buckets: 32,
        };
        let newest = AnalysisConfig {
            mode: PayloadMode::Spectrum,
            max_buckets: 80,
        };
        let replace2 = h.worker().replace_with_config(project(2), waveform);
        let no_spectrum = h.worker().lookup_spectrum(Time::ZERO);
        let replace3 = h.worker().replace_with_config(project(3), newest);
        let latest_request = h.worker().request(time(65), 15);
        let old_budget = h.worker().lookup_spectrum(time(100));
        let invalidated = h.worker().lookup_spectrum(time(65));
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
        let during_latest = h.worker().lookup_spectrum(time(65));
        latest.release();
        let ready = h.observer.spectrum_until(h.worker(), time(65), |value| {
            matches!(value, SpectrumLookup::Ready(_))
        });
        let backward = h.observer.spectrum_until(h.worker(), time(4), |value| {
            matches!(value, SpectrumLookup::Ready(_))
        });
        let signed = h.observer.window_until(h.worker(), time(65), |value| {
            !matches!(value, EnvelopeLookup::Pending)
        });
        let derived = h.observer.lookup_until(h.worker(), time(65), |value| {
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
        assert_eq!(warm, SpectrumLookup::Ready(spectrum(1, 100)));
        assert_eq!(
            no_spectrum,
            SpectrumLookup::Failed(LevelError::SpectrumUnavailable.into())
        );
        assert_eq!(
            old_budget,
            SpectrumLookup::Failed(
                LevelError::CacheLimit {
                    requested: 100,
                    limit: 80
                }
                .into()
            )
        );
        assert_eq!(invalidated, SpectrumLookup::Pending);
        assert_eq!(
            during_latest,
            SpectrumLookup::Pending,
            "late old {outcome:?} leaked into replacement"
        );
        assert_eq!(
            ready,
            SpectrumLookup::Ready(spectrum(3, 65)),
            "lookahead must not substitute bucket 80"
        );
        assert_eq!(backward, SpectrumLookup::Ready(spectrum(3, 4)));
        assert_eq!(signed, EnvelopeLookup::Ready(window(3, 65)));
        assert_eq!(derived, Lookup::Ready(envelope(3, 65).peak()));
        assert_eq!(max_active, 1);
        let born: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Created(id, thread) => Some((*id, *thread)),
                _ => None,
            })
            .collect();
        assert_eq!(born.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(born[0].1, born[1].1, "replacement spawned another worker");
        let configured: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Configured(id, config) => Some((*id, *config)),
                _ => None,
            })
            .collect();
        assert_eq!(configured, [(1, config), (3, newest)]);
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
            "replacement preceded old native owner cleanup"
        );
    }
}
