use super::*;
use crate::transcription_review::worker;
use ct_model::Project;
use std::path::PathBuf;
use std::sync::mpsc::{SyncSender, sync_channel};

pub(super) struct Authority {
    marks: Marks,
    pub project: Arc<Project>,
    pin: Arc<verification::SourcePin>,
    files: Vec<(PathBuf, worker::SourceSnapshot)>,
}
impl Authority {
    pub fn capture(app: &EditorApp) -> Result<Self, ()> {
        let marks = app
            .transcription_review
            .transcripts
            .span
            .marks
            .clone()
            .ok_or(())?;
        if !marks.current(app) {
            return Err(());
        }
        let pin = Arc::clone(
            &app.transcription_review
                .transcripts
                .verified
                .as_ref()
                .ok_or(())?
                .1,
        );
        let project = Arc::new(app.root_project().clone());
        // Match E20's conservative full media inventory, including media that
        // may feed sidechains. Missing unrelated files can refuse this audition.
        let files = project
            .media
            .iter()
            .map(|item| {
                worker::SourceSnapshot::capture(&item.path).map(|file| (item.path.clone(), file))
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| ())?;
        Ok(Self {
            marks,
            project,
            pin,
            files,
        })
    }
    pub fn current(&self, app: &EditorApp) -> bool {
        self.marks.current(app)
            && app.root_project() == self.project.as_ref()
            && app
                .transcription_review
                .transcripts
                .verified
                .as_ref()
                .is_some_and(|(_, pin)| Arc::ptr_eq(pin, &self.pin))
            && self.files.iter().all(|(path, file)| file.matches(path))
            && self
                .pin
                .verify(&self.marks.stamp.media.path, &AtomicBool::new(false))
                .is_ok()
    }
}

pub(super) struct Pending {
    job: Option<mix::RenderJob>,
    capture: Option<Authority>,
    cancelled: bool,
    retirement: SyncSender<(mix::RenderJob, Arc<verification::SourcePin>)>,
}
impl Pending {
    pub fn spawn(
        capture: Authority,
        window: std::ops::Range<Time>,
        rate: u32,
        ctx: &Context,
    ) -> Result<Self, ()> {
        // Establish the final-drop join owner BEFORE creating any native render
        // work. On ordinary Stop/close we retain this job and poll it to Join.
        let (retirement, receiver) =
            sync_channel::<(mix::RenderJob, Arc<verification::SourcePin>)>(1);
        let _retirement = std::thread::Builder::new()
            .name("transcript-audition-retire".into())
            .spawn(move || {
                if let Ok((job, pin)) = receiver.recv() {
                    drop(job); // existing E20 Drop cancels and joins native work here
                    drop(pin);
                }
            })
            .map_err(|_| ())?;
        let request = mix::RenderRequest {
            original: Arc::clone(&capture.project),
            aligned: Arc::clone(&capture.project),
            window,
            rate,
        };
        let ctx = ctx.clone();
        let job = mix::RenderJob::spawn(request, Arc::new(move || ctx.request_repaint()))
            .map_err(|_| ())?;
        Ok(Self {
            job: Some(job),
            capture: Some(capture),
            cancelled: false,
            retirement,
        })
    }
    pub fn cancel(&mut self) {
        self.cancelled = true;
        if let Some(job) = &self.job {
            job.cancel();
        }
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }
    pub fn is_finished(&self) -> bool {
        self.job.as_ref().is_none_or(mix::RenderJob::is_finished)
    }
    pub fn current(&self, app: &EditorApp) -> bool {
        self.cancelled
            || self
                .capture
                .as_ref()
                .is_some_and(|capture| capture.current(app))
    }
    pub fn finish(&mut self) -> Option<Result<(mix::PreparedPair, Authority), mix::Error>> {
        let result = self.job.as_mut()?.try_finish()?;
        self.job = None;
        Some(result.and_then(|pair| {
            self.capture
                .take()
                .map(|capture| (pair, capture))
                .ok_or(mix::Error::WorkerFailed)
        }))
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel();
        if let Some(job) = self.job.take() {
            // Capacity is one and this is the sole send. The receiver is already
            // alive and performs no fallible work before recv. Never join here.
            let pin = Arc::clone(&self.capture.as_ref().unwrap().pin);
            let _ = self.retirement.send((job, pin));
        }
    }
}
