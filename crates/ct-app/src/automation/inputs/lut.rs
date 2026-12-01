//! One explicit LUT approval; cancelled/stale workers keep their real Join and pins.
use super::{Approved, Stamp};
use crate::{
    EditorApp,
    automation::{
        input_grants::approved_lut::LutCandidate,
        protocol::{Code, Failure},
        runtime::{LutInputState, LutInputView},
        session::automation_mutation_ready,
    },
};
use egui::Context;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};
pub(in crate::automation) struct Grant {
    pub id: u64,
    pub stamp: Stamp,
    pub approved: Approved,
    pub _parsed: ct_engine::lut::CubeLut,
}
struct Job {
    id: u64,
    stamp: Stamp,
    stop: Arc<AtomicBool>,
    approved: Option<Arc<Approved>>,
    worker: Option<JoinHandle<Result<ct_engine::lut::CubeLut, String>>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[derive(Default)]
pub(in crate::automation) struct Access {
    pending: Option<(LutCandidate, Stamp)>,
    pub grant: Option<Grant>,
    job: Option<Job>,
    display: Option<String>,
    state: Option<LutInputState>,
    error: Option<String>,
    pub retained: Vec<Approved>,
    #[cfg(test)]
    pub hold: Option<Arc<AtomicBool>>,
}
impl Access {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn resources(&self) -> usize {
        usize::from(self.grant.is_some())
            + usize::from(self.job.is_some())
            + self
                .retained
                .iter()
                .map(Approved::resource_count)
                .sum::<usize>()
    }
    pub fn view(&self) -> Option<LutInputView> {
        Some(LutInputView {
            path: self.display.clone()?,
            state: self.state?,
            error: self.error.clone(),
            grant: self.grant.as_ref().map(|grant| grant.id),
        })
    }
    pub fn cancel(&mut self) {
        self.pending = None;
        if let Some(grant) = self.grant.take() {
            self.retained.push(grant.approved);
        }
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Release);
        }
        self.state = None;
        self.display = None;
        self.error = None;
    }
    pub fn choose(&mut self, app: &EditorApp, path: PathBuf) -> Result<(), Failure> {
        self.cancel();
        if self.busy() {
            return Err(Failure::new(
                Code::Busy,
                "previous LUT preparation is still retiring",
            ));
        }
        let candidate = LutCandidate::new(path).map_err(super::fail)?;
        self.display = Some(candidate.display());
        self.state = Some(LutInputState::Review);
        self.pending = Some((candidate, Stamp::capture(app)));
        Ok(())
    }
    pub fn approve(&mut self, app: &EditorApp, id: u64) -> Result<(), Failure> {
        let (candidate, stamp) = self
            .pending
            .take()
            .ok_or_else(|| super::fail("choose a LUT first"))?;
        if !stamp.matches(app) {
            self.cancel();
            return Err(Failure::new(
                Code::StaleDocument,
                "document changed during LUT approval",
            ));
        }
        let read = match candidate.approve() {
            Ok(read) => read,
            Err(error) => {
                self.state = Some(LutInputState::Failed);
                self.error = Some(error.to_string());
                return Err(super::fail(error));
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&stop);
        // The UI owner keeps a strong pin even if spawn fails or the worker panics.
        let approved = Arc::clone(&read.approved);
        #[cfg(test)]
        let hold = self.hold.take();
        let worker = std::thread::Builder::new()
            .name("ct-approved-lut".into())
            .spawn(move || {
                #[cfg(test)]
                while hold
                    .as_ref()
                    .is_some_and(|hold| !hold.load(Ordering::Acquire))
                    && !cancelled.load(Ordering::Acquire)
                {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                read.read(&cancelled)
            });
        match worker {
            Ok(worker) => {
                self.job = Some(Job {
                    id,
                    stamp,
                    stop,
                    approved: Some(approved),
                    worker: Some(worker),
                });
                self.state = Some(LutInputState::Preparing);
                self.error = None;
                Ok(())
            }
            Err(_) => {
                self.retained
                    .push(Arc::try_unwrap(approved).ok().expect("unstarted LUT owner"));
                self.state = Some(LutInputState::Failed);
                self.error = Some("could not start LUT worker".into());
                Err(super::fail("could not start LUT worker"))
            }
        }
    }
    pub fn poll(&mut self, app: &EditorApp, ctx: &Context) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, stamp)| !stamp.matches(app))
        {
            self.cancel();
        }
        if self
            .grant
            .as_ref()
            .is_some_and(|grant| !grant.stamp.matches(app))
        {
            self.cancel();
        }
        let Some(job) = &mut self.job else { return };
        if !job.stamp.matches(app) {
            job.stop.store(true, Ordering::Release);
        }
        if !job.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        let mut job = self.job.take().expect("finished LUT job");
        let result = job.worker.take().expect("owned worker").join();
        let approved = Arc::try_unwrap(job.approved.take().expect("LUT owner"))
            .ok()
            .expect("joined LUT pin custody");
        let ready = !job.stop.load(Ordering::Acquire)
            && job.stamp.matches(app)
            && automation_mutation_ready(app).is_ok()
            && !ctx.egui_wants_keyboard_input()
            && !app.state.project_format.is_open();
        match result.unwrap_or_else(|_| Err("LUT preparation failed".into())) {
            Ok(parsed) if ready && approved.validate().is_ok() => {
                self.grant = Some(Grant {
                    id: job.id,
                    stamp: job.stamp.clone(),
                    approved,
                    _parsed: parsed,
                });
                self.state = Some(LutInputState::Ready);
                self.error = None;
            }
            result => {
                self.retained.push(approved);
                if self.display.is_some() {
                    self.state = Some(LutInputState::Failed);
                    self.error = Some(
                        result
                            .err()
                            .unwrap_or_else(|| "LUT approval became stale or busy".into()),
                    );
                }
            }
        }
        ctx.request_repaint();
    }
    pub fn consume(&mut self) {
        if let Some(grant) = self.grant.take() {
            self.retained.push(grant.approved);
        }
        self.display = None;
        self.state = None;
        self.error = None;
    }
}
#[cfg(all(test, windows))]
#[path = "lut/tests.rs"]
mod tests;
