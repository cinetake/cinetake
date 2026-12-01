//! One actor owns all native lifetimes, generation cleanup and publication.
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::registry::Registry;
use super::*;

pub(super) fn worker(
    shared: Arc<Shared>,
    wake: crossbeam_channel::Receiver<()>,
    repaint: Repaint,
    mut factory: Box<Factory>,
) {
    struct Ended(Arc<Shared>);
    impl Drop for Ended {
        fn drop(&mut self) {
            let (views, retired) = {
                let mut state = self.0.lock();
                (
                    std::mem::replace(&mut state.views, shared::empty_views()),
                    state.retired.take(),
                )
            };
            drop((views, retired));
            self.0.ended.store(true, Ordering::Release);
        }
    }
    let _ended = Ended(shared.clone());
    loop {
        let (retired, pending) = {
            let mut state = shared.lock();
            let pending = if state.pending {
                state.pending = false;
                Some(state.generation.clone())
            } else {
                None
            };
            (state.retired.take(), pending)
        };
        // The preceding Registry has already dropped all native/context owners.
        // Retire its populated mirror before constructing any next-generation native owner.
        drop(retired);
        if shared.stopped.load(Ordering::Acquire) {
            return;
        }
        let Some(generation) = pending else {
            if wake.recv().is_err() {
                return;
            }
            continue;
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            generation_work(&shared, &generation, &wake, &repaint, factory.as_mut())
        }))
        .unwrap_or(Err(WorkerError::WorkerFailed.into()));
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
    factory: &mut Factory,
) -> Result<(), ScopedWorkerError> {
    let mut registry = Registry::new(generation.clone());
    loop {
        if shared.interrupted(generation) {
            return Ok(());
        }
        let demand = {
            let state = shared.lock();
            if !Arc::ptr_eq(&state.generation, generation) {
                return Ok(());
            }
            state.demand
        };
        let Some((index, target)) = registry.next(&demand) else {
            if wake.recv().is_err() {
                return Ok(());
            }
            continue;
        };
        let visit = registry.visit(index, target, &|| shared.interrupted(generation), factory)?;
        let (retired, notify_now) = {
            let mut state = shared.lock();
            if !Arc::ptr_eq(&state.generation, generation) || shared.interrupted(generation) {
                return Ok(());
            }
            if let Some(view) = visit.view {
                state.views[index] = Some(view);
            }
            let before = state.views[index].as_ref().map_or(0, |view| view.completed);
            let retired = if let Some(update) = visit.update {
                state.views[index]
                    .as_mut()
                    .ok_or(WorkerError::WorkerFailed)?
                    .publish(update)?
            } else {
                None
            };
            let notify_now = visit.failure.is_some()
                || state.demand[index].is_some_and(|wanted| {
                    before < wanted.visible && visit.completed >= wanted.visible
                });
            state.failures[index] = visit.failure;
            (retired, notify_now)
        };
        drop(retired);
        if notify_now {
            notify(repaint);
        }
    }
}

fn notify(repaint: &Repaint) {
    let _ = catch_unwind(AssertUnwindSafe(|| repaint()));
}
