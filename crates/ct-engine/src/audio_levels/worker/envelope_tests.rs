//! Mode/budget transitions use the actual owner and mailbox before work starts.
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
            |_, _| panic!("held worker is stopped before its factory"),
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

#[test]
fn envelope_budget_is_rejected_before_launch_and_before_replacing_a_valid_generation() {
    let invalid = config(
        PayloadMode::Waveform,
        super::super::MAX_ENVELOPE_BUCKETS + 1,
    );
    assert!(matches!(
        LevelWorker::start_with_config_using(
            Arc::new(Project::default()),
            invalid,
            Arc::new(|| {}),
            |_, _| panic!("invalid config reached factory"),
            |_| panic!("invalid config reached launch"),
        ),
        Err(WorkerError::Level(LevelError::InvalidBudget))
    ));
    let h = Held::new(config(PayloadMode::Waveform, 145));
    h.worker.request(time(65), 80).unwrap();
    let original = h.worker.shared.lock().generation.clone();
    assert!(matches!(
        h.worker
            .replace_with_config(Arc::new(Project::default()), invalid),
        Err(WorkerError::Level(LevelError::InvalidBudget))
    ));
    let state = h.worker.shared.lock();
    assert!(Arc::ptr_eq(&state.generation, &original));
    assert!(!original.cancelled.load(Ordering::Acquire));
    assert_eq!(state.demand.unwrap().horizon, 145);
}

#[test]
fn replacement_retains_current_mode_and_only_clamps_prefetch() {
    let h = Held::new(config(PayloadMode::Peaks, 145));
    h.worker.request(time(65), 100).unwrap();
    h.worker
        .replace_with_config(
            Arc::new(Project::default()),
            config(PayloadMode::Waveform, 80),
        )
        .unwrap();
    {
        let state = h.worker.shared.lock();
        assert_eq!(state.demand.unwrap().visible, 65);
        assert_eq!(state.demand.unwrap().horizon, 80);
    }
    h.worker.replace(Arc::new(Project::default())).unwrap();
    assert_eq!(
        h.worker.shared.lock().generation.config,
        config(PayloadMode::Waveform, 80)
    );
    h.worker
        .replace_with_config(
            Arc::new(Project::default()),
            config(PayloadMode::Waveform, 180),
        )
        .unwrap();
    assert_eq!(h.worker.shared.lock().demand.unwrap().horizon, 165);
    h.worker
        .replace_with_config(
            Arc::new(Project::default()),
            config(PayloadMode::Waveform, 64),
        )
        .unwrap();
    assert!(h.worker.shared.lock().demand.is_none());
    assert!(matches!(
        h.worker.request(time(65), 0),
        Err(WorkerError::Level(LevelError::CacheLimit {
            requested: 65,
            limit: 64
        }))
    ));
    assert!(h.worker.shared.lock().demand.is_none());
    h.worker.request(time(1), usize::MAX).unwrap();
    assert_eq!(h.worker.shared.lock().demand.unwrap().horizon, 64);
}

#[test]
fn window_zero_needs_capability_and_one_uncontended_generation_observation() {
    let h = Held::new(config(PayloadMode::Peaks, 0));
    assert_eq!(
        h.worker.lookup_window(Time::ZERO),
        EnvelopeLookup::Failed(LevelError::WaveformUnavailable.into())
    );
    h.worker
        .replace_with_config(
            Arc::new(Project::default()),
            config(PayloadMode::Waveform, 0),
        )
        .unwrap();
    assert_eq!(
        h.worker.lookup_window(Time::ZERO),
        EnvelopeLookup::Ready([StereoEnvelope::default(); WINDOW_BUCKETS])
    );
    let state = h.worker.shared.lock();
    assert_eq!(h.worker.lookup_window(Time::ZERO), EnvelopeLookup::Pending);
    assert_eq!(
        h.worker.lookup(Time::ZERO),
        Lookup::Ready(StereoPeak::default())
    );
    drop(state);
    assert_eq!(
        h.worker.lookup_window(time(1)),
        EnvelopeLookup::Failed(
            LevelError::CacheLimit {
                requested: 1,
                limit: 0
            }
            .into()
        )
    );
}
