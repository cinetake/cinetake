//! Explicit input approvals and owned, cancellable media-bin imports.
use super::{
    input_grants::{Approved, Candidate, same_spelling},
    protocol::*,
    session::{automation_mutation_ready, notify_changed},
};
use crate::{EditorApp, document::Document, scoped_editor::EditorOwner};
use ct_model::{MediaInfo, MediaItem};
use egui::Context;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

#[derive(Clone)]
pub(super) struct Stamp {
    owner: EditorOwner,
    instance: u64,
    epoch: u64,
    revision: u64,
    focus: Vec<ct_model::ClipId>,
}
impl Stamp {
    pub fn capture(app: &EditorApp) -> Self {
        Self {
            owner: app.doc.editor.owner(),
            instance: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            focus: app.doc.editor.path().to_vec(),
        }
    }
    pub fn matches(&self, app: &EditorApp) -> bool {
        self.owner == app.doc.editor.owner()
            && self.instance == app.doc.instance_id()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.focus == app.doc.editor.path()
    }
}
pub(super) struct Pending {
    pub candidate: Candidate,
    pub stamp: Stamp,
    pub title: String,
}
pub(super) struct Grant {
    pub id: u64,
    pub approved: Approved,
    pub stamp: Stamp,
}
#[path = "inputs/imported.rs"]
mod imported;
pub(super) use imported::same_source;
use imported::{Imported, MAX_SUCCESSFUL_IMPORTS};

#[path = "inputs/effect_review.rs"]
pub(super) mod effect_review;

#[path = "inputs/lut.rs"]
pub(super) mod lut;

type ProbeResults = Vec<Result<MediaInfo, String>>;
struct ImportJob {
    id: u64,
    stamp: Stamp,
    approved: Option<Approved>,
    paths: Vec<PathBuf>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<ProbeResults>>,
    state: String,
    results: Vec<ImportResult>,
}
impl Drop for ImportJob {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[derive(Default)]
pub(super) struct Inputs {
    pub lut: lut::Access,
    pub effect_review: effect_review::Access,
    pub pending: Option<Pending>,
    pub project: Option<Grant>,
    pub media: Option<Grant>,
    job: Option<ImportJob>,
    imported: Vec<Imported>,
    /// Runtime moves these into its app-lifetime retention before dropping a session.
    pub retained: Vec<Approved>,
    #[cfg(test)]
    pub hold: Option<Arc<AtomicBool>>,
}
pub(super) fn fail(e: impl std::fmt::Display) -> Failure {
    Failure::new(Code::InvalidRequest, &e.to_string())
}
impl Inputs {
    pub fn busy(&self) -> bool {
        self.effect_review.busy()
            || self.lut.busy()
            || self.job.as_ref().is_some_and(|j| j.worker.is_some())
    }
    pub fn approved_resources(&self) -> usize {
        self.project
            .as_ref()
            .map_or(0, |grant| grant.approved.resource_count())
            + self
                .media
                .as_ref()
                .map_or(0, |grant| grant.approved.resource_count())
            + self
                .job
                .as_ref()
                .and_then(|job| job.approved.as_ref())
                .map_or(0, Approved::resource_count)
            + self
                .retained
                .iter()
                .map(Approved::resource_count)
                .sum::<usize>()
            + self.lut.resources()
            + self.effect_review.resources()
    }
    pub fn owns_job(&self, id: u64) -> bool {
        self.job.as_ref().is_some_and(|j| j.id == id)
    }
    pub fn cancel(&mut self) {
        self.lut.cancel();
        self.effect_review.cancel();
        if let Some(j) = &mut self.job
            && j.worker.is_some()
        {
            j.stop.store(true, Ordering::Release);
            j.state = "cancelling".into();
        }
    }
    pub fn revoke(&mut self) {
        self.cancel();
        self.pending = None;
        self.imported.clear();
        for grant in [self.project.take(), self.media.take()]
            .into_iter()
            .flatten()
        {
            let mut approved = grant.approved;
            approved.release_project_file();
            self.retained.push(approved);
        }
    }
    pub fn last_job(&self) -> Option<String> {
        self.job.as_ref().map(|j| format!("{}: {}", j.id, j.state))
    }
    pub fn status(&self, id: u64) -> Result<Outcome, Failure> {
        let j = self
            .job
            .as_ref()
            .filter(|j| j.id == id)
            .ok_or_else(|| Failure::new(Code::NotFound, "import job no longer retained"))?;
        Ok(Outcome::Import {
            job: U64(j.id),
            state: j.state.clone(),
            items: j.results.clone(),
        })
    }
    pub fn start_import(
        &mut self,
        app: &EditorApp,
        grant: u64,
        job_id: u64,
    ) -> Result<Outcome, Failure> {
        let g = self
            .media
            .as_ref()
            .filter(|g| g.id == grant)
            .ok_or_else(|| Failure::new(Code::NotFound, "media grant is absent or expired"))?;
        if !g.stamp.matches(app) {
            return Err(Failure::new(
                Code::StaleDocument,
                "approve media again after document changes",
            ));
        }
        g.approved.validate().map_err(fail)?;
        let paths = g.approved.media_paths();
        // Check room for every possible successful adoption before any
        // native work. Refused/failed paths do not manufacture source authority.
        if !self.import_capacity(paths.len()) {
            return Err(Failure::new(
                Code::ResourceLimit,
                "successful import authority capacity is exhausted",
            ));
        }
        let worker_paths = paths.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&stop);
        #[cfg(test)]
        let hold = self.hold.take();
        let worker = std::thread::Builder::new()
            .name("ct-granted-import".into())
            .spawn(move || {
                let results = worker_paths
                    .iter()
                    .map(|path| {
                        if cancelled.load(Ordering::Acquire) {
                            return Err("cancelled".into());
                        }
                        // Deliberately no sibling cursor/marker discovery. Only explicit files are approved.
                        let result =
                            ct_media::probe(path).map_err(|_| "media could not be analyzed".into());
                        if cancelled.load(Ordering::Acquire) {
                            Err("cancelled".into())
                        } else {
                            result
                        }
                    })
                    .collect();
                #[cfg(test)]
                while hold.as_ref().is_some_and(|h| !h.load(Ordering::Acquire))
                    && !cancelled.load(Ordering::Acquire)
                {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                results
            })
            .map_err(|_| fail("could not start import worker"))?;
        self.job = Some(ImportJob {
            id: job_id,
            stamp: Stamp::capture(app),
            approved: Some(self.media.take().expect("validated grant").approved),
            paths,
            stop,
            worker: Some(worker),
            state: "running".into(),
            results: Vec::new(),
        });
        self.status(job_id)
    }
    pub fn poll(&mut self, app: &mut EditorApp, ctx: &Context) {
        self.lut.poll(app, ctx);
        self.effect_review.poll(app, ctx);
        self.retained.append(&mut self.effect_review.retained);
        self.retained.append(&mut self.lut.retained);
        let Some(j) = &mut self.job else { return };
        if j.worker.is_none() {
            return;
        }
        if !j.stamp.matches(app) {
            j.stop.store(true, Ordering::Release);
            j.state = "stale".into();
        }
        if !j.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        let results = j.worker.take().expect("finished worker").join();
        if j.stop.load(Ordering::Acquire) {
            if j.state != "stale" {
                j.state = "cancelled".into();
            }
        } else if automation_mutation_ready(app).is_err() || ctx.egui_wants_keyboard_input() {
            j.state = "stale".into();
        } else if let Ok(results) = results {
            for (index, (path, result)) in j.paths.iter().zip(results).enumerate() {
                let mut item_result = ImportResult {
                    index: index as u32,
                    media: None,
                    error: None,
                };
                match result {
                    Err(error) => item_result.error = Some(error),
                    Ok(info) => {
                        if self.imported.len() >= MAX_SUCCESSFUL_IMPORTS {
                            item_result.error =
                                Some("successful import authority capacity is exhausted".into());
                        } else if app
                            .root_project()
                            .media
                            .iter()
                            // Older automation stored extended-length spellings,
                            // and long paths keep them.
                            .any(|m| same_spelling(&m.path, path))
                        {
                            item_result.error = Some("file is already in this project".into());
                        } else {
                            let id = app.media.reserve_id(app.doc.root_project());
                            let item = MediaItem {
                                id,
                                path: path.clone(),
                                name: path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned(),
                                info,
                                cursor: None,
                                provenance: None,
                            };
                            let adopted = item.clone();
                            match app.doc.editor.apply(
                                "Import media",
                                |project| -> Result<(), ()> {
                                    project.media.push(item);
                                    Ok(())
                                },
                            ) {
                                Ok(_) => {
                                    // Only actual successful native-result adoption
                                    // grants this session-local source permission.
                                    self.imported.push(Imported::capture(app, adopted));
                                    item_result.media = Some(U64(id.0));
                                    notify_changed(app);
                                }
                                Err(_) => item_result.error = Some("media adoption refused".into()),
                            }
                        }
                    }
                }
                j.results.push(item_result);
            }
            app.media.sync(app.doc.root_project());
            j.state = if j.results.iter().any(|r| r.error.is_some()) {
                "completed_with_errors"
            } else {
                "completed"
            }
            .into();
            ctx.request_repaint();
        } else {
            j.state = "failed".into();
        }
        // Also retain refused inputs: decoder/library jobs may still have contexts.
        if let Some(approved) = j.approved.take() {
            self.retained.push(approved);
        }
    }
    pub fn open(&mut self, app: &mut EditorApp, grant: u64) -> Result<Outcome, Failure> {
        if app.doc.is_dirty() {
            return Err(Failure::new(
                Code::Busy,
                "save the current document in the UI before opening a granted project",
            ));
        }
        let g = self
            .project
            .as_ref()
            .filter(|g| g.id == grant)
            .ok_or_else(|| Failure::new(Code::NotFound, "project grant is absent or expired"))?;
        if !g.stamp.matches(app) {
            return Err(Failure::new(
                Code::StaleDocument,
                "approve the project again after document changes",
            ));
        }
        g.approved.validate().map_err(fail)?;
        let mut approved = self.project.take().expect("validated grant").approved;
        let project = approved.project.take().expect("project grant");
        let path = approved.path.clone();
        // The exact parsed candidate is adopted, never reread after resource approval.
        let settings = app.settings.clone();
        app.load_document(Document::new(project, Some(path)));
        app.settings = settings;
        approved.release_project_file();
        self.retained.push(approved);
        Ok(Outcome::Opened {
            session_revoked: true,
        })
    }
}
