//! One thread reads and drops one native source before starting its replacement.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;

pub(super) fn worker(
    shared: Arc<Shared>,
    wake: crossbeam_channel::Receiver<()>,
    repaint: Repaint,
    mut analyzer: impl FnMut(&Request, &dyn Fn() -> bool) -> Result<Report, AnalysisError>,
) {
    struct Ended(Arc<Shared>);
    impl Drop for Ended {
        fn drop(&mut self) {
            let pending = {
                let mut state = self.0.lock();
                state.active = false;
                state.pending.take()
            };
            drop(pending);
            self.0.ended.store(true, Ordering::Release);
        }
    }
    let _ended = Ended(shared.clone());
    loop {
        if shared.stopped.load(Ordering::Acquire) {
            return;
        }
        let pending = {
            let mut state = shared.lock();
            let pending = state.pending.take();
            // Taking and activating are one state transition: is_busy cannot
            // observe a false gap before native ownership begins.
            state.active = pending.is_some();
            pending
        };
        let Some(generation) = pending else {
            if wake.recv().is_err() {
                return;
            }
            continue;
        };
        struct Active(Arc<Shared>);
        impl Drop for Active {
            fn drop(&mut self) {
                self.0.lock().active = false;
            }
        }
        let active = Active(shared.clone());
        if shared.interrupted(&generation) {
            continue;
        }
        let result = catch_unwind(AssertUnwindSafe(|| {
            analyzer(&generation.request, &|| shared.interrupted(&generation))
                .map(Arc::new)
                .map_err(WorkerError::from)
        }))
        .unwrap_or(Err(WorkerError::WorkerFailed))
        .map_err(Arc::new);
        // Native locals and panic cleanup have completed before publication.
        drop(active);
        let publish = {
            let mut state = shared.lock();
            if state.is_current(&generation) && !shared.interrupted(&generation) {
                state.result = Some(result);
                true
            } else {
                false
            }
        };
        if publish {
            // Notification failure must not kill subsequent requests.
            let _ = catch_unwind(AssertUnwindSafe(|| repaint()));
        }
    }
}
