//! Two-stage package preparation and approval; no automatic custom-effect adoption.
use super::{Approved, Stamp};
use crate::{
    EditorApp,
    automation::{
        input_grants::approved_effect::EffectCandidate,
        protocol::{Code, Failure},
        runtime::{ColorEffectInputState, ColorEffectInputView},
        session::automation_mutation_ready,
    },
};
use ct_model::custom_color::CustomColorPackage;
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
    pub package: CustomColorPackage,
    pub approved: Approved,
}
struct Reviewed {
    candidate: EffectCandidate,
    stamp: Stamp,
    package: CustomColorPackage,
}
struct Job {
    candidate: Option<Arc<EffectCandidate>>,
    stamp: Stamp,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<CustomColorPackage, String>>>,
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
    review: Option<Reviewed>,
    ready: Option<Grant>,
    job: Option<Job>,
    display: Option<String>,
    state: Option<ColorEffectInputState>,
    error: Option<String>,
    pub retained: Vec<Approved>,
    #[cfg(test)]
    pub hold: Option<Arc<AtomicBool>>,
}
impl Access {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    /// Unregistered worker/review pins are bounded separately to one16KiB candidate.
    pub fn resources(&self) -> usize {
        usize::from(self.ready.is_some())
            + self
                .retained
                .iter()
                .map(Approved::resource_count)
                .sum::<usize>()
    }
    pub fn grant(&self) -> Option<u64> {
        self.ready.as_ref().map(|grant| grant.id)
    }
    pub fn view(&self) -> Option<ColorEffectInputView> {
        let package = self
            .review
            .as_ref()
            .map(|review| &review.package)
            .or_else(|| self.ready.as_ref().map(|grant| &grant.package));
        Some(ColorEffectInputView {
            path: self.display.clone()?,
            state: self.state?,
            name: package.map(|package| package.name.clone()),
            author: package.map(|package| package.author.clone()),
            license: package.map(|package| package.license.clone()),
            grant: self.grant(),
            error: self.error.clone(),
        })
    }
    pub fn cancel(&mut self) {
        self.review = None;
        if let Some(grant) = self.ready.take() {
            self.retained.push(grant.approved);
        }
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Release);
        }
        // Job retains its candidate and actual Join through retirement.
        self.display = None;
        self.state = None;
        self.error = None;
    }
    pub fn choose(&mut self, app: &EditorApp, path: PathBuf) -> Result<(), Failure> {
        self.cancel();
        if self.busy() {
            return Err(Failure::new(
                Code::Busy,
                "previous package preparation is still retiring",
            ));
        }
        let candidate = Arc::new(EffectCandidate::new(path).map_err(super::fail)?);
        self.display = Some(candidate.display());
        let worker_candidate = Arc::clone(&candidate);
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&stop);
        #[cfg(test)]
        let hold = self.hold.take();
        let worker = std::thread::Builder::new()
            .name("ct-effect-package-review".into())
            .spawn(move || {
                #[cfg(test)]
                while hold
                    .as_ref()
                    .is_some_and(|hold| !hold.load(Ordering::Acquire))
                    && !cancelled.load(Ordering::Acquire)
                {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                worker_candidate.prepare(&cancelled)
            });
        match worker {
            Ok(worker) => {
                self.job = Some(Job {
                    candidate: Some(candidate),
                    stamp: Stamp::capture(app),
                    stop,
                    worker: Some(worker),
                });
                self.state = Some(ColorEffectInputState::Preparing);
                self.error = None;
                Ok(())
            }
            Err(_) => {
                self.state = Some(ColorEffectInputState::Failed);
                self.error = Some("could not start package preparation".into());
                Err(super::fail("could not start package preparation"))
            }
        }
    }
    pub fn poll(&mut self, app: &EditorApp, ctx: &Context) {
        if self
            .review
            .as_ref()
            .is_some_and(|review| !review.stamp.matches(app))
            || self
                .ready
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
        let mut job = self.job.take().expect("finished package job");
        let result = job.worker.take().expect("owned worker").join();
        let candidate = Arc::try_unwrap(job.candidate.take().expect("candidate pins"))
            .ok()
            .expect("joined package candidate custody");
        let current = !job.stop.load(Ordering::Acquire)
            && job.stamp.matches(app)
            && automation_mutation_ready(app).is_ok()
            && !ctx.egui_wants_keyboard_input()
            && !app.state.project_format.is_open()
            && !app.custom_color.is_open();
        match result.unwrap_or_else(|_| Err("package preparation failed".into())) {
            Ok(package) if current => {
                self.review = Some(Reviewed {
                    candidate,
                    stamp: job.stamp.clone(),
                    package,
                });
                self.state = Some(ColorEffectInputState::Review);
                self.error = None;
            }
            result => {
                if self.display.is_some() {
                    self.state = Some(ColorEffectInputState::Failed);
                    self.error = Some(
                        result
                            .err()
                            .unwrap_or_else(|| "package review became stale or busy".into()),
                    );
                }
            }
        }
        // Unregistered pins release only here after actual Join on cancellation/error.
        ctx.request_repaint();
    }
    pub fn approve(&mut self, app: &EditorApp, id: u64) -> Result<(), Failure> {
        let review = self
            .review
            .take()
            .ok_or_else(|| super::fail("wait for package metadata review first"))?;
        if !review.stamp.matches(app) {
            self.cancel();
            return Err(Failure::new(
                Code::StaleDocument,
                "document changed during effect approval",
            ));
        }
        let approved = match review.candidate.approve() {
            Ok(approved) => approved,
            Err(error) => {
                self.state = Some(ColorEffectInputState::Failed);
                self.error = Some(error.to_string());
                return Err(super::fail(error));
            }
        };
        self.ready = Some(Grant {
            id,
            stamp: review.stamp,
            package: review.package,
            approved,
        });
        self.state = Some(ColorEffectInputState::Ready);
        self.error = None;
        Ok(())
    }
    /// Pure handler lookup: source observation is immutable under retained file pins.
    pub fn current(&self, app: &EditorApp, id: u64) -> Result<&Grant, Failure> {
        let grant = self
            .ready
            .as_ref()
            .filter(|grant| grant.id == id)
            .ok_or_else(|| {
                Failure::new(
                    Code::NotFound,
                    "effect grant is absent, consumed or expired",
                )
            })?;
        if !grant.stamp.matches(app) {
            return Err(Failure::new(
                Code::StaleDocument,
                "approve the effect again after document changes",
            ));
        }
        Ok(grant)
    }
    pub fn consume(&mut self, id: u64) -> Result<(), Failure> {
        if !self.ready.as_ref().is_some_and(|grant| grant.id == id) {
            return Err(Failure::new(
                Code::NotFound,
                "effect grant is absent, consumed or expired",
            ));
        }
        let grant = self.ready.take().expect("qualified ready grant");
        self.retained.push(grant.approved);
        self.display = None;
        self.state = None;
        self.error = None;
        Ok(())
    }
}
#[cfg(all(test, windows))]
#[path = "effect_review/tests.rs"]
mod tests;
