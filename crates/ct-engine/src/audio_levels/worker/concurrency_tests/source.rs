//! Source-only replacements use the real worker, the same snapshot and one owner.
use super::*;
use crate::mixer::TrackBusError;
use ct_model::TrackId;

fn config(mode: PayloadMode) -> AnalysisConfig {
    AnalysisConfig {
        mode,
        max_buckets: 160,
    }
}

#[test]
fn held_source_only_replacements_never_publish_old_signals_or_overlap_owners() {
    for outcome in [Outcome::Complete, Outcome::Error, Outcome::Panic] {
        let snapshot = project(71);
        let pointer = Arc::as_ptr(&snapshot) as usize;
        let source_a = AnalysisSource::RootTrackPreMaster(snapshot.timeline.tracks[0].id);
        let source_b = AnalysisSource::RootTrackPreMaster(snapshot.timeline.tracks[1].id);
        let first = Arc::new(Gate::default());
        let old = Arc::new(Gate::default());
        let cleanup = Arc::new(Gate::default());
        let latest = Arc::new(Gate::default());
        let mut initial = Plan::new([
            Action::held(&first, Outcome::Complete),
            Action::held(&old, outcome),
        ]);
        initial.drop_gate = Some(cleanup.clone());
        let h = Harness::with_source(
            snapshot.clone(),
            AnalysisSource::Composition,
            config(PayloadMode::Spectrum),
            [
                (1, initial),
                (3, Plan::new([Action::held(&latest, Outcome::Complete)])),
            ],
            vec![first.clone(), old.clone(), cleanup.clone(), latest.clone()],
        );
        let request = h.worker().request(time(100), 0);
        let entered = h.observer.until(|events| {
            events
                .iter()
                .any(|event| matches!(event, Event::Entered(1, 0, 100)))
        });
        first.release();
        let prefix = h.observer.spectrum_until(h.worker(), time(100), |value| {
            !matches!(value, SpectrumLookup::Pending)
        });
        let generation = h.worker().shared.lock().generation.clone();
        let invalid = h.worker().replace_with_source(
            snapshot.clone(),
            AnalysisSource::RootTrackPreMaster(TrackId(u64::MAX)),
            config(PayloadMode::Peaks),
        );
        let invalid_kept = {
            let state = h.worker().shared.lock();
            Arc::ptr_eq(&state.generation, &generation)
                && !generation.cancelled.load(Ordering::Acquire)
                && state.generation.config == config(PayloadMode::Spectrum)
        };
        let prefix_after_invalid = h.observer.spectrum_until(h.worker(), time(100), |value| {
            !matches!(value, SpectrumLookup::Pending)
        });
        let forward = h.worker().request(time(120), 0);
        let continued = h.observer.until(|events| {
            events
                .iter()
                .any(|event| matches!(event, Event::Entered(1, 100, 120)))
        });
        let replace_a = h.worker().replace_with_source(
            snapshot.clone(),
            source_a,
            config(PayloadMode::Waveform),
        );
        let replace_b = h.worker().replace_with_source(
            snapshot.clone(),
            source_b,
            config(PayloadMode::Spectrum),
        );
        let newest = h.worker().request(time(40), 0);
        let invalidated = h.worker().lookup_spectrum(time(100));
        old.release();
        let dropping = h.observer.until(|events| {
            events
                .iter()
                .any(|event| matches!(event, Event::Dropping(1, _)))
        });
        let no_early_owner = h
            .observer
            .no_extra_creation_for(Duration::from_millis(30), 1);
        cleanup.release();
        let adopted = h.observer.until(|events| {
            events
                .iter()
                .filter(|event| matches!(event, Event::Created(..)))
                .count()
                >= 2
        });
        let while_held = h.worker().lookup_spectrum(time(40));
        latest.release();
        let result = h.observer.spectrum_until(h.worker(), time(40), |value| {
            !matches!(value, SpectrumLookup::Pending)
        });
        let (events, timed_out, max_active) = h.finish();
        assert!(!timed_out && entered && continued && dropping && adopted && no_early_owner);
        assert!(
            request.is_ok()
                && forward.is_ok()
                && replace_a.is_ok()
                && replace_b.is_ok()
                && newest.is_ok()
        );
        assert_eq!(prefix, SpectrumLookup::Ready(fixture::spectrum(1, 100)));
        assert_eq!(
            invalid,
            Err(LevelError::Source(TrackBusError::MissingTrack).into())
        );
        assert!(invalid_kept);
        assert_eq!(prefix_after_invalid, prefix);
        assert_eq!(invalidated, SpectrumLookup::Pending);
        assert_eq!(while_held, SpectrumLookup::Pending);
        assert_eq!(result, SpectrumLookup::Ready(fixture::spectrum(3, 40)));
        assert_eq!(max_active, 1);
        let sources: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Source(id, source) => Some((*id, *source)),
                _ => None,
            })
            .collect();
        assert_eq!(sources, [(1, AnalysisSource::Composition), (3, source_b)]);
        let snapshots: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Snapshot(id, address) => Some((*id, *address)),
                _ => None,
            })
            .collect();
        assert_eq!(snapshots, [(1, pointer), (3, pointer)]);
        let born: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Created(id, thread) => Some((*id, *thread)),
                _ => None,
            })
            .collect();
        assert_eq!(born.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(born[0].1, born[1].1);
        let dropped = events
            .iter()
            .position(|event| matches!(event, Event::Dropped(1)))
            .unwrap();
        let created = events
            .iter()
            .position(|event| matches!(event, Event::Created(3, _)))
            .unwrap();
        assert!(dropped < created);
    }
}

#[test]
fn inherited_source_and_config_reach_the_factory_on_every_replacement() {
    let snapshot = project(72);
    let source = AnalysisSource::RootTrackPreMaster(snapshot.timeline.tracks[0].id);
    let h = Harness::with_source(
        snapshot.clone(),
        source,
        config(PayloadMode::Spectrum),
        [],
        vec![],
    );
    h.worker().request(time(20), 0).unwrap();
    let first = h.observer.spectrum_until(h.worker(), time(20), |value| {
        !matches!(value, SpectrumLookup::Pending)
    });
    h.worker().replace(snapshot.clone()).unwrap();
    let second = h.observer.spectrum_until(h.worker(), time(20), |value| {
        !matches!(value, SpectrumLookup::Pending)
    });
    h.worker()
        .replace_with_config(snapshot, config(PayloadMode::Waveform))
        .unwrap();
    let third = h.observer.window_until(h.worker(), time(20), |value| {
        !matches!(value, EnvelopeLookup::Pending)
    });
    let (events, timed_out, max_active) = h.finish();
    assert!(!timed_out);
    assert_eq!(first, SpectrumLookup::Ready(fixture::spectrum(2, 20)));
    assert_eq!(second, first);
    assert_eq!(third, EnvelopeLookup::Ready(fixture::window(2, 20)));
    assert_eq!(max_active, 1);
    let sources: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Source(id, source) => Some((*id, *source)),
            _ => None,
        })
        .collect();
    assert_eq!(sources, [(2, source); 3]);
    let configs: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Configured(_, config) => Some(*config),
            _ => None,
        })
        .collect();
    assert_eq!(
        configs,
        [
            config(PayloadMode::Spectrum),
            config(PayloadMode::Spectrum),
            config(PayloadMode::Waveform)
        ]
    );
}
