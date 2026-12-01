//! Reviewed ordinary captions for one owned source; runtime state only.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ct_engine::transcription::Cue;
use ct_model::{EditError, Time};
use egui::Context;

use crate::EditorApp;

pub(crate) mod backend;
mod release_identity;
pub use backend::Language;
pub mod commands;
mod identity;
mod model_download;
mod panel;
pub mod transcripts;
pub(crate) mod worker;
pub use panel::{show, show_window};
pub fn open(app: &mut EditorApp) {
    panel::open(app);
}

type Repaint = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Preparing,
    Starting,
    Recognizing,
    Ready,
    Cancelling,
    Cancelled,
    Stale,
    Failed,
    Applied,
    SavedTranscript,
}

/// Test seam for held completion, not a substitute for the real child acceptance.
trait Running: Send {
    fn status(&self) -> worker::Status;
    fn cancel(&self);
    fn is_finished(&self) -> bool;
    fn retire(&mut self);
}

impl Running for worker::Worker {
    fn status(&self) -> worker::Status {
        self.status()
    }
    fn cancel(&self) {
        self.cancel();
    }
    fn is_finished(&self) -> bool {
        self.is_finished()
    }
    fn retire(&mut self) {
        self.retire();
    }
}

struct Active {
    stamp: identity::Stamp,
}

struct Row {
    cue: Cue,
    included: bool,
}

struct Draft {
    accepted: Arc<worker::Report>,
    rows: Vec<Row>,
    selected: Option<usize>,
}

pub struct Review {
    transcripts: transcripts::View,
    replace_transcript: Option<transcripts::Confirmation>,
    open: bool,
    profile: backend::ModelProfile,
    model: Option<PathBuf>,
    vad: Option<PathBuf>,
    runtime: Option<Arc<backend::RuntimeConfig>>,
    model_owner: Arc<()>,
    download: model_download::Setup,
    language: backend::Language,
    repaint: Repaint,
    worker: Option<Box<dyn Running>>,
    active: Option<Active>,
    draft: Option<Draft>,
    phase: Phase,
    after_retirement: Option<Phase>,
    error: Option<String>,
    serial: u64,
    /// The window being recognized of a long source, from zero, and their number.
    part: Option<(usize, usize)>,
}

impl Review {
    pub fn new(ctx: &Context) -> Self {
        let ctx = ctx.clone();
        Self {
            transcripts: transcripts::View::default(),
            replace_transcript: None,
            open: false,
            profile: backend::ModelProfile::SmallQ8,
            model: None,
            vad: None,
            runtime: None,
            model_owner: Arc::new(()),
            download: model_download::Setup::default(),
            language: backend::Language::English,
            repaint: Arc::new(move || ctx.request_repaint()),
            worker: None,
            active: None,
            draft: None,
            phase: Phase::Idle,
            after_retirement: None,
            error: None,
            serial: 0,
            part: None,
        }
    }

    pub(crate) fn profile(&self) -> backend::ModelProfile {
        self.profile
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// While a long source is recognized: the window (from zero) and their number.
    pub fn part(&self) -> Option<(usize, usize)> {
        (self.phase == Phase::Recognizing)
            .then_some(self.part)
            .flatten()
    }

    pub fn is_busy(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
    }

    /// Revocation is immediate; cancellation completion waits for actual teardown.
    fn invalidate(&mut self, terminal: Phase) {
        self.replace_transcript = None;
        self.active = None;
        self.draft = None;
        if let Some(worker) = &self.worker {
            worker.cancel();
        }
        if self.is_busy() {
            self.phase = Phase::Cancelling;
            self.after_retirement = Some(terminal);
        } else {
            self.phase = terminal;
            self.after_retirement = None;
        }
    }

    fn retire_finished(&mut self) {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.is_finished())
        {
            let mut worker = self.worker.take().expect("finished worker");
            worker.retire();
        }
        if self.worker.is_none()
            && let Some(terminal) = self.after_retirement.take()
        {
            self.phase = terminal;
        }
    }
}

/// Called by actual selection transitions, including before a LocalView restore.
pub fn selection_changed(app: &mut EditorApp) {
    transcripts::selection_changed(app);
    if app.transcription_review.active.is_some() || app.transcription_review.draft.is_some() {
        app.transcription_review.invalidate(Phase::Stale);
    }
}

/// An explicit source choice revokes held recognition even before the next paint.
pub(crate) fn source_changed(app: &mut EditorApp) {
    selection_changed(app);
}

pub fn cancel(app: &mut EditorApp) {
    app.transcription_review.invalidate(Phase::Cancelled);
}

pub fn set_language(app: &mut EditorApp, language: backend::Language) {
    if app.transcription_review.language != language {
        app.transcription_review.invalidate(Phase::Stale);
        app.transcription_review.language = language;
    }
}

/// A profile is an explicit session-only choice, not a request to acquire files.
/// Retain the common VAD selection, but require a new matching speech-model choice.
pub(crate) fn set_profile(app: &mut EditorApp, profile: backend::ModelProfile) -> bool {
    let review = &mut app.transcription_review;
    if review.profile == profile {
        return false;
    }
    review.model_owner = Arc::new(());
    review.download.cancel();
    review.invalidate(Phase::Stale);
    review.profile = profile;
    review.model = None;
    review.runtime = None;
    review.error = None;
    true
}

/// Same-path reselection also creates a new configuration owner and revokes work.
pub fn configure(app: &mut EditorApp, model: PathBuf, vad: PathBuf) -> bool {
    let review = &mut app.transcription_review;
    review.model_owner = Arc::new(());
    review.invalidate(Phase::Stale);
    review.model = Some(model.clone());
    review.vad = Some(vad.clone());
    review.runtime = None;
    let configured = match review.profile {
        backend::ModelProfile::SmallQ8 => backend::RuntimeConfig::installed(model, vad),
        profile => backend::RuntimeConfig::installed_profile(profile, model, vad),
    };
    match configured {
        Ok(runtime) => {
            review.runtime = Some(Arc::new(runtime));
            review.error = None;
            if !review.is_busy() {
                review.phase = Phase::Idle;
            }
            true
        }
        Err(error) => {
            review.error = Some(error.to_string());
            if !review.is_busy() {
                review.phase = Phase::Failed;
            }
            false
        }
    }
}

pub fn can_start(app: &EditorApp) -> bool {
    app.transcription_review.worker.is_none()
        && app
            .transcription_review
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.profile() == app.transcription_review.profile)
        && identity::eligible(app).is_some()
}

pub fn start(app: &mut EditorApp, ctx: &Context) -> bool {
    start_with(app, ctx, |request, repaint| {
        worker::Worker::spawn(request, repaint).map(|worker| Box::new(worker) as Box<dyn Running>)
    })
}

fn start_with(
    app: &mut EditorApp,
    ctx: &Context,
    spawn: impl FnOnce(worker::Request, Repaint) -> Result<Box<dyn Running>, String>,
) -> bool {
    update(app, ctx);
    if !can_start(app) {
        return false;
    }
    app.finish_live_edit();
    let stamp = match identity::Stamp::capture(app) {
        Ok(stamp) => stamp,
        Err(error) => {
            app.transcription_review.invalidate(Phase::Failed);
            app.transcription_review.error = Some(error);
            return false;
        }
    };
    let Some(serial) = app.transcription_review.serial.checked_add(1) else {
        return false;
    };
    let request = stamp.request();
    let review = &mut app.transcription_review;
    review.invalidate(Phase::Idle);
    review.retire_finished();
    match spawn(request, Arc::clone(&review.repaint)) {
        Ok(worker) => {
            review.serial = serial;
            review.part = None;
            review.worker = Some(worker);
            review.active = Some(Active { stamp });
            review.phase = Phase::Preparing;
            review.error = None;
            ctx.request_repaint_after(Duration::from_millis(50));
            true
        }
        Err(error) => {
            review.phase = Phase::Failed;
            review.error = Some(error);
            false
        }
    }
}

/// Runs before and after complete app frames, even with the drawer hidden.
pub fn update(app: &mut EditorApp, ctx: &Context) {
    transcripts::update(app, ctx);
    model_download::update(app, ctx);
    if app
        .transcription_review
        .active
        .as_ref()
        .is_some_and(|active| !active.stamp.current(app))
    {
        app.transcription_review.invalidate(Phase::Stale);
    }
    let review = &mut app.transcription_review;
    if review.active.is_none() {
        review.retire_finished();
        if review.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        return;
    }
    let Some(worker) = &review.worker else {
        return;
    };
    let finished = worker.is_finished();
    match worker.status() {
        worker::Status::Preparing => review.phase = Phase::Preparing,
        worker::Status::Starting => review.phase = Phase::Starting,
        worker::Status::Recognizing => review.phase = Phase::Recognizing,
        worker::Status::RecognizingPart(part, total) => {
            review.phase = Phase::Recognizing;
            review.part = Some((part, total));
        }
        worker::Status::Ready(report) if finished => {
            let active = review.active.as_ref().expect("active job");
            if !active.stamp.files_current() || !report.source.matches(&active.stamp.media.path) {
                review.invalidate(Phase::Stale);
            } else if let Err(error) =
                validate_cues(&report.cues, active.stamp.clip.start, active.stamp.end())
            {
                review.invalidate(Phase::Failed);
                review.error = Some(error.to_owned());
            } else {
                review.draft = Some(Draft {
                    rows: report
                        .cues
                        .iter()
                        .cloned()
                        .map(|cue| Row {
                            cue,
                            included: true,
                        })
                        .collect(),
                    selected: (!report.cues.is_empty()).then_some(0),
                    accepted: report,
                });
                review.phase = Phase::Ready;
            }
        }
        worker::Status::Ready(_) => review.phase = Phase::Recognizing,
        worker::Status::Cancelled => review.invalidate(Phase::Cancelled),
        worker::Status::Failed(error) => {
            review.invalidate(Phase::Failed);
            review.error = Some(error);
        }
    }
    if finished {
        review.retire_finished();
    }
    if review.is_busy() {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

fn validate_cues(cues: &[Cue], start: Time, end: Time) -> Result<(), &'static str> {
    if cues.len() > 4096 {
        return Err("cap-generate-invalid-cues");
    }
    let mut text_bytes = 0usize;
    for cue in cues {
        let duration = cue.end.ticks().checked_sub(cue.start.ticks());
        if cue.start < Time::ZERO
            || cue.start < start
            || cue.end > end
            || duration.is_none_or(|ticks| ticks < Time::from_millis(1).ticks())
            || cue.text.trim().is_empty()
            || cue.text.len() > 64 * 1024
        {
            return Err("cap-generate-invalid-cues");
        }
        text_bytes = text_bytes
            .checked_add(cue.text.len())
            .ok_or("cap-generate-invalid-cues")?;
        if text_bytes > 1024 * 1024 {
            return Err("cap-generate-invalid-cues");
        }
    }
    Ok(())
}

pub fn can_apply(app: &EditorApp) -> bool {
    let review = &app.transcription_review;
    if review.phase != Phase::Ready || review.is_busy() {
        return false;
    }
    let (Some(active), Some(draft)) = (&review.active, &review.draft) else {
        return false;
    };
    active.stamp.current(app) && draft.rows.iter().any(|row| row.included)
}

/// Exactly one reviewed append transaction; neither import replacement nor widening.
pub fn apply(app: &mut EditorApp, ctx: &Context) -> bool {
    update(app, ctx);
    if !can_apply(app) {
        return false;
    }
    if !app
        .transcription_review
        .active
        .as_ref()
        .unwrap()
        .stamp
        .files_current()
    {
        app.transcription_review.invalidate(Phase::Stale);
        return false;
    }
    app.finish_live_edit();
    update(app, ctx);
    if !can_apply(app) {
        return false;
    }
    let review = &mut app.transcription_review;
    let active = review.active.as_ref().expect("current active");
    let draft = review.draft.as_ref().expect("accepted draft");
    if !active.stamp.files_current() || !draft.accepted.source.matches(&active.stamp.media.path) {
        review.invalidate(Phase::Stale);
        return false;
    }
    let cues: Vec<_> = draft
        .rows
        .iter()
        .filter(|row| row.included)
        .map(|row| row.cue.clone())
        .collect();
    if let Err(error) = validate_cues(&cues, active.stamp.clip.start, active.stamp.end()) {
        review.error = Some(error.to_owned());
        return false;
    }
    let active = review.active.take().expect("consume accepted owner once");
    review.draft = None;
    review.replace_transcript = None;
    let ids = app.edit(&ct_i18n::tr("cap-generate-apply"), move |project| {
        if project.timeline.captions != active.stamp.destination
            || project.timeline.clip(active.stamp.clip.id) != Some(&active.stamp.clip)
            || project.media(active.stamp.media.id) != Some(&active.stamp.media)
        {
            return Err(EditError::Nothing);
        }
        let mut ids = Vec::with_capacity(cues.len());
        for cue in cues {
            // Prevalidation ensures add's minimum/clamp are exact no-ops and cannot overflow.
            ids.push(project.timeline.captions.add(cue.start, cue.end, cue.text));
        }
        Ok(ids)
    });
    if let Some(ids) = ids {
        app.transcription_review.phase = Phase::Applied;
        app.transcription_review.error = None;
        crate::ui::captions::select(app, ids.first().copied());
        true
    } else {
        app.transcription_review.phase = Phase::Stale;
        false
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod native_tests;

#[cfg(test)]
mod native_long_tests;

#[cfg(all(test, windows))]
mod native_turbo_tests;
