//! Source preflight and replacement are atomic before the evaluator runs.
use super::*;
use crate::mixer::TrackBusError;
use ct_model::TrackId;

struct Held {
    worker: LevelWorker,
    release: std::sync::mpsc::Sender<()>,
}

impl Held {
    fn new(project: Arc<Project>, source: AnalysisSource, config: AnalysisConfig) -> Self {
        let (release, wait) = std::sync::mpsc::channel();
        let worker = LevelWorker::start_with_source_using(
            project,
            source,
            config,
            Arc::new(|| {}),
            |_, _, _| panic!("held worker is stopped before its factory"),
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

fn missing() -> WorkerError {
    LevelError::Source(TrackBusError::MissingTrack).into()
}

#[test]
fn missing_source_is_rejected_before_launch_even_with_zero_budget() {
    for mode in [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ] {
        let result = LevelWorker::start_with_source_using(
            Arc::new(Project::default()),
            AnalysisSource::RootTrackPreMaster(TrackId(u64::MAX)),
            config(mode, 0),
            Arc::new(|| {}),
            |_, _, _| panic!("invalid source reached factory"),
            |_| panic!("invalid source reached launcher"),
        );
        assert_eq!(result.err(), Some(missing()));
    }
    let result = LevelWorker::start_with_source_using(
        Arc::new(Project::default()),
        AnalysisSource::RootTrackPreMaster(TrackId(u64::MAX)),
        config(PayloadMode::Peaks, MAX_BUCKETS + 1),
        Arc::new(|| {}),
        |_, _, _| panic!("invalid configuration reached factory"),
        |_| panic!("invalid configuration reached launcher"),
    );
    assert_eq!(result.err(), Some(LevelError::InvalidBudget.into()));
}

#[test]
fn explicit_and_preserved_invalid_sources_leave_all_generation_state_unchanged() {
    let project = Arc::new(Project::default());
    let source = AnalysisSource::RootTrackPreMaster(project.timeline.tracks[1].id);
    let selected = config(PayloadMode::Spectrum, 80);
    let h = Held::new(project.clone(), source, selected);
    h.worker.request(time(65), 100).unwrap();
    let original = h.worker.shared.lock().generation.clone();
    {
        let mut state = h.worker.shared.lock();
        state.failure = Some(LevelError::NonFiniteSamples.into());
        state.view = Some(pages::View::new(selected).unwrap());
    }
    let mut without = (*project).clone();
    without.timeline.tracks.pop();
    let without = Arc::new(without);
    for result in [
        h.worker.replace_with_source(
            project.clone(),
            AnalysisSource::RootTrackPreMaster(TrackId(u64::MAX)),
            config(PayloadMode::Peaks, 10),
        ),
        h.worker.replace(without.clone()),
        h.worker
            .replace_with_config(without, config(PayloadMode::Waveform, 10)),
    ] {
        assert_eq!(result, Err(missing()));
        let state = h.worker.shared.lock();
        assert!(Arc::ptr_eq(&state.generation, &original));
        assert!(!original.cancelled.load(Ordering::Acquire));
        assert_eq!(state.generation.source, source);
        assert_eq!(state.generation.config, selected);
        assert_eq!(state.demand.unwrap().visible, 65);
        assert_eq!(state.demand.unwrap().horizon, 80);
        assert_eq!(state.failure, Some(LevelError::NonFiniteSamples.into()));
        assert!(state.view.is_some() && state.retired.is_none());
        assert!(Arc::ptr_eq(state.pending.as_ref().unwrap(), &project));
    }
    assert_eq!(
        h.worker.lookup_spectrum(time(65)),
        SpectrumLookup::Failed(LevelError::NonFiniteSamples.into())
    );
}

#[test]
fn source_only_replacement_and_legacy_replacement_preserve_exact_identity_rules() {
    let project = Arc::new(Project::default());
    let source = AnalysisSource::RootTrackPreMaster(project.timeline.tracks[0].id);
    let h = Held::new(
        project.clone(),
        AnalysisSource::Composition,
        config(PayloadMode::Peaks, 145),
    );
    h.worker.request(time(65), 100).unwrap();
    let first = h.worker.shared.lock().generation.clone();
    h.worker
        .replace_with_source(project.clone(), source, config(PayloadMode::Spectrum, 80))
        .unwrap();
    let second = {
        let state = h.worker.shared.lock();
        assert!(first.cancelled.load(Ordering::Acquire));
        assert!(!Arc::ptr_eq(&state.generation, &first));
        assert_eq!(state.generation.source, source);
        assert_eq!(state.generation.config, config(PayloadMode::Spectrum, 80));
        assert_eq!(state.demand.unwrap().horizon, 80);
        state.generation.clone()
    };
    h.worker.replace(project.clone()).unwrap();
    assert!(second.cancelled.load(Ordering::Acquire));
    {
        let state = h.worker.shared.lock();
        assert_eq!(state.generation.source, source);
        assert_eq!(state.generation.config, config(PayloadMode::Spectrum, 80));
    }
    h.worker
        .replace_with_config(project, config(PayloadMode::Waveform, 64))
        .unwrap();
    let state = h.worker.shared.lock();
    assert_eq!(state.generation.source, source);
    assert_eq!(state.generation.config, config(PayloadMode::Waveform, 64));
    assert!(
        state.demand.is_none(),
        "visible request beyond replacement budget is not clamped"
    );
}
