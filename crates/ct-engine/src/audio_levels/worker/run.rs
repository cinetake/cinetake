//! The sole worker constructs, evaluates, and destroys every native evaluator.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::pages::{Update, View};
use super::*;

const QUANTUM: usize = 100;

pub(super) fn worker(
    shared: Arc<Shared>,
    wake: crossbeam_channel::Receiver<()>,
    repaint: Repaint,
    mut factory: impl FnMut(
        Arc<Project>,
        AnalysisSource,
        AnalysisConfig,
    ) -> Result<Box<dyn Evaluation>, LevelError>,
) {
    // Also covers an unexpected failure outside a generation's catch boundary.
    struct Ended(Arc<Shared>);
    impl Drop for Ended {
        fn drop(&mut self) {
            let (view, retired, pending) = {
                let mut state = self.0.lock();
                (
                    state.view.take(),
                    state.retired.take(),
                    state.pending.take(),
                )
            };
            // Even when the UI retains a stopped owner, its eventual Drop must
            // not release a large populated mirror on the UI thread.
            drop((view, retired, pending));
            self.0.ended.store(true, Ordering::Release);
        }
    }
    let _ended = Ended(shared.clone());
    loop {
        let (retired, pending) = {
            let mut state = shared.lock();
            let retired = state.retired.take();
            let pending = state
                .pending
                .take()
                .map(|project| (state.generation.clone(), project));
            (retired, pending)
        };
        // Native ownership from the previous generation has already left its
        // catch scope, and its published mirror is freed before the next factory.
        drop(retired);
        if shared.stopped.load(Ordering::Acquire) {
            return;
        }
        let Some((generation, project)) = pending else {
            if wake.recv().is_err() {
                return;
            }
            continue;
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            generation_work(&shared, &generation, &wake, &repaint, project, &mut factory)
        }))
        .unwrap_or(Err(WorkerError::WorkerFailed));
        // generation_work's local evaluator is gone before any failure appears.
        if let Err(error) = result {
            let publish = {
                let mut state = shared.lock();
                if Arc::ptr_eq(&state.generation, &generation) && !shared.interrupted(&generation) {
                    state.failure = Some(error);
                    true
                } else {
                    false
                }
            };
            if publish {
                notify(&repaint);
            }
        }
    }
}

fn generation_work(
    shared: &Shared,
    generation: &Arc<Generation>,
    wake: &crossbeam_channel::Receiver<()>,
    repaint: &Repaint,
    project: Arc<Project>,
    factory: &mut impl FnMut(
        Arc<Project>,
        AnalysisSource,
        AnalysisConfig,
    ) -> Result<Box<dyn Evaluation>, LevelError>,
) -> Result<(), WorkerError> {
    if shared.interrupted(generation) {
        return Ok(());
    }
    let view = View::new(generation.config)?;
    let mut evaluator = factory(project, generation.source, generation.config)?;
    {
        let mut state = shared.lock();
        if !Arc::ptr_eq(&state.generation, generation) || shared.interrupted(generation) {
            return Ok(());
        }
        debug_assert!(state.retired.is_none());
        state.view = Some(view);
    }
    let mut published = 0;
    loop {
        if shared.interrupted(generation) {
            return Ok(());
        }
        let demand = shared.lock().demand;
        let Some(demand) = demand.filter(|demand| demand.horizon > published) else {
            if wake.recv().is_err() {
                return Ok(());
            }
            continue;
        };
        let target = demand.horizon.min(published.saturating_add(QUANTUM));
        let result = evaluator.evaluate(time(target), &|| shared.interrupted(generation));
        if shared.interrupted(generation) {
            return Ok(());
        }
        let completed = evaluator.completed_buckets();
        if completed > target {
            return Err(WorkerError::WorkerFailed);
        }
        let update = Update::build(evaluator.as_ref(), published, generation.config)?;
        let (replaced, repaint_now) = {
            let mut state = shared.lock();
            if !Arc::ptr_eq(&state.generation, generation) || shared.interrupted(generation) {
                return Ok(());
            }
            let repaint_now = state
                .demand
                .is_some_and(|wanted| wanted.visible > published && wanted.visible <= completed);
            let replaced = state
                .view
                .as_mut()
                .ok_or(WorkerError::WorkerFailed)?
                .publish(update)?;
            (replaced, repaint_now)
        };
        drop(replaced);
        if repaint_now {
            notify(repaint);
        }
        result?;
        if completed <= published {
            return Err(WorkerError::WorkerFailed);
        }
        published = completed;
    }
}

fn notify(repaint: &Repaint) {
    // A caller's notification must not kill the mailbox loop or native cleanup.
    let _ = catch_unwind(AssertUnwindSafe(|| repaint()));
}
