//! Public lookup observes one generation and a bounded completed prefix.
use super::concurrency_tests::fixture::{self, window};
use super::*;

struct Held {
    worker: LevelWorker,
    release: std::sync::mpsc::Sender<()>,
}
impl Held {
    fn new(config: AnalysisConfig) -> Self {
        let (release, wait) = std::sync::mpsc::channel();
        let worker = LevelWorker::start_with_config_using(
            Arc::new(Project::default()),
            config,
            Arc::new(|| {}),
            |_, _| panic!("held worker stops before factory"),
            move |work| {
                std::thread::Builder::new().spawn(move || {
                    let _ = wait.recv();
                    work();
                })
            },
        )
        .unwrap();
        Self { worker, release }
    }
}
impl Drop for Held {
    fn drop(&mut self) {
        self.worker.stop();
        let _ = self.release.send(());
        if let Some(thread) = self.worker.thread.take() {
            let result = thread.join();
            if !std::thread::panicking() {
                result.unwrap();
            }
        }
    }
}
fn config(mode: PayloadMode, max_buckets: usize) -> AnalysisConfig {
    AnalysisConfig { mode, max_buckets }
}

struct Known(usize);
impl Evaluation for Known {
    fn evaluate(&mut self, _: Time, _: &dyn Fn() -> bool) -> Result<StereoPeak, LevelError> {
        panic!("lookup cannot render")
    }
    fn cached(&self, at: Time) -> Option<StereoPeak> {
        self.cached_spectrum_bucket(at).map(|b| b.envelope.peak())
    }
    fn cached_envelope(&self, at: Time) -> Option<StereoEnvelope> {
        self.cached_spectrum_bucket(at).map(|b| b.envelope)
    }
    fn cached_spectrum_bucket(&self, at: Time) -> Option<SpectrumBucket> {
        let count = bucket_count(at) as usize;
        (count > 0 && count <= self.0).then(|| SpectrumBucket {
            envelope: fixture::envelope(2, count),
            bands: fixture::bands(2, count),
        })
    }
    fn completed_buckets(&self) -> usize {
        self.0
    }
}

#[test]
fn spectrum_capability_budget_and_contention_are_generation_bound() {
    let invalid = config(
        PayloadMode::Spectrum,
        super::super::MAX_SPECTRUM_BUCKETS + 1,
    );
    assert!(matches!(
        LevelWorker::start_with_config_using(
            Arc::new(Project::default()),
            invalid,
            Arc::new(|| {}),
            |_, _| panic!("invalid budget reached factory"),
            |_| panic!("invalid budget launched"),
        ),
        Err(WorkerError::Level(LevelError::InvalidBudget))
    ));
    for mode in [PayloadMode::Peaks, PayloadMode::Waveform] {
        let h = Held::new(config(mode, 100));
        assert_eq!(
            h.worker.lookup_spectrum(Time::ZERO),
            SpectrumLookup::Failed(LevelError::SpectrumUnavailable.into())
        );
        assert_eq!(
            h.worker.lookup_spectrum(time(5)),
            SpectrumLookup::Failed(LevelError::SpectrumUnavailable.into())
        );
    }
    let h = Held::new(config(PayloadMode::Spectrum, 100));
    h.worker.request(time(5), 75).unwrap();
    let original = h.worker.shared.lock().generation.clone();
    assert!(matches!(
        h.worker
            .replace_with_config(Arc::new(Project::default()), invalid),
        Err(WorkerError::Level(LevelError::InvalidBudget))
    ));
    {
        let state = h.worker.shared.lock();
        assert!(Arc::ptr_eq(&state.generation, &original));
        assert!(!original.cancelled.load(Ordering::Acquire));
        assert_eq!(state.demand.unwrap().horizon, 80);
        assert_eq!(
            h.worker.lookup_spectrum(Time::ZERO),
            SpectrumLookup::Pending
        );
        assert_eq!(h.worker.lookup_spectrum(time(5)), SpectrumLookup::Pending);
    }
    assert_eq!(
        h.worker.lookup_spectrum(Time::ZERO),
        SpectrumLookup::Ready(SpectrumSnapshot {
            window: [StereoEnvelope::default(); WINDOW_BUCKETS],
            bands: None,
        })
    );
    assert_eq!(
        h.worker.lookup_spectrum(time(4)),
        SpectrumLookup::Pending,
        "startup envelope is not guessed"
    );
    h.worker.replace(Arc::new(Project::default())).unwrap();
    assert_eq!(
        h.worker.shared.lock().generation.config,
        config(PayloadMode::Spectrum, 100)
    );
}

#[test]
fn spectrum_lookup_uses_requested_bucket_and_one_complete_signed_window() {
    let h = Held::new(config(PayloadMode::Spectrum, 100));
    h.worker.request(time(5), 75).unwrap();
    let mut view = pages::View::new(config(PayloadMode::Spectrum, 100)).unwrap();
    drop(
        view.publish(
            pages::Update::build(&Known(80), 0, config(PayloadMode::Spectrum, 100)).unwrap(),
        )
        .unwrap(),
    );
    {
        let mut state = h.worker.shared.lock();
        state.view = Some(view);
        state.failure = Some(LevelError::NonFiniteSamples.into());
    }
    for count in [1, 4, 5, 63, 64, 65, 80, 6, 2] {
        assert_eq!(
            h.worker.lookup_spectrum(time(count)),
            SpectrumLookup::Ready(fixture::spectrum(2, count))
        );
        assert_eq!(
            h.worker.lookup_window(time(count)),
            EnvelopeLookup::Ready(window(2, count))
        );
        assert_eq!(
            h.worker.lookup(time(count)),
            Lookup::Ready(fixture::envelope(2, count).peak())
        );
    }
    assert_eq!(
        h.worker.lookup_spectrum(time(81)),
        SpectrumLookup::Failed(LevelError::NonFiniteSamples.into())
    );
    assert_eq!(
        h.worker.lookup_spectrum(time(101)),
        SpectrumLookup::Failed(
            LevelError::CacheLimit {
                requested: 101,
                limit: 100
            }
            .into()
        )
    );
    h.worker.stop();
    assert_eq!(
        h.worker.lookup_spectrum(time(5)),
        SpectrumLookup::Failed(WorkerError::Stopped)
    );
}
