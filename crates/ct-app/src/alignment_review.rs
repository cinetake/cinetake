//! Reviewed audio alignment. Drafts and audition never replace the live Project.
use crate::EditorApp;
use ct_model::Time;
use egui::Context;
use std::{ops::Range, sync::Arc, time::Duration};
pub(crate) mod audition;
pub mod commands;
mod identity;
mod movement;
mod panel;
mod worker;
pub use panel::show_window;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Analyzing,
    Cancelling,
    Cancelled,
    Stale,
    Failed,
    Ready,
    Applied,
}
struct Draft {
    plan: movement::Plan,
    reports: Vec<worker::Report>,
    windows: Vec<Range<Time>>,
    audition_target: usize,
}
pub struct Review {
    open: bool,
    selection_owner: identity::SelectionOwner,
    reference_choice: Option<ct_model::ClipId>,
    target_choices: Vec<ct_model::ClipId>,
    confirmed: bool,
    active: Option<Arc<identity::Stamp>>,
    worker: Option<worker::Worker>,
    draft: Option<Draft>,
    phase: Phase,
    error: Option<String>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    output: Option<audition::Output>,
    render: Option<audition::RenderJob>,
    rendered: Option<Arc<audition::PreparedPair>>,
    audition_files: Vec<(
        std::path::PathBuf,
        crate::transcription_review::worker::SourceSnapshot,
    )>,
    requested_mode: Option<audition::Mode>,
    native_output_allowed: bool,
    supplied_output: Option<(ct_audio::AudioOutput, ct_audio::AudioSink)>,
}
impl Review {
    pub fn new(ctx: &Context) -> Self {
        let ctx = ctx.clone();
        Self {
            open: false,
            selection_owner: Default::default(),
            reference_choice: None,
            target_choices: Vec::new(),
            confirmed: false,
            active: None,
            worker: None,
            draft: None,
            phase: Phase::Idle,
            error: None,
            repaint: Arc::new(move || ctx.request_repaint()),
            output: None,
            render: None,
            rendered: None,
            audition_files: Vec::new(),
            requested_mode: None,
            native_output_allowed: true,
            supplied_output: None,
        }
    }
    pub(crate) fn native_output_allowed(&self) -> bool {
        self.native_output_allowed
    }
    pub(crate) fn owns_audition(&self) -> bool {
        self.output.is_some() || self.render.is_some()
    }
    pub(crate) fn disable_native_output(&mut self) {
        self.native_output_allowed = false;
    }
    /// Supplies an explicitly owned output for embedded/manual workflows. This
    /// neither starts playback nor changes the accepted analysis or its owner.
    pub fn set_audition_output(
        &mut self,
        output: ct_audio::AudioOutput,
        sink: ct_audio::AudioSink,
    ) -> bool {
        if self.is_busy() || self.output.is_some() {
            return false;
        }
        output.set_paused(true);
        self.supplied_output = Some((output, sink));
        true
    }
    pub fn phase(&self) -> Phase {
        if self.active.is_none() && self.is_busy() {
            Phase::Cancelling
        } else {
            self.phase
        }
    }
    /// True only while the dedicated output is feeding or draining its buffer.
    pub fn is_auditioning(&self) -> bool {
        self.output
            .as_ref()
            .is_some_and(audition::Output::is_playing)
    }

    pub fn audition_window(&self) -> Option<Range<Time>> {
        self.rendered.as_ref().map(|pair| pair.window())
    }
    pub fn is_busy(&self) -> bool {
        self.worker.is_some() || self.render.is_some()
    }
    fn stop_audio(&mut self) {
        if let Some(output) = &mut self.output {
            output.stop();
        }
        self.output = None;
        self.requested_mode = None;
        self.rendered = None;
        self.audition_files.clear();
        if let Some(render) = &self.render {
            render.cancel();
        }
    }
    fn invalidate(&mut self, phase: Phase) {
        self.active = None;
        self.draft = None;
        if let Some(worker) = &self.worker {
            worker.cancel();
        }
        self.stop_audio();
        self.phase = phase;
    }
}
pub fn open(app: &mut EditorApp) {
    app.alignment_review.open = true;
}
pub fn cancel(app: &mut EditorApp) {
    app.alignment_review.invalidate(Phase::Cancelled);
}
pub fn selection_changed(app: &mut EditorApp) {
    app.alignment_review.selection_owner.rotate();
    app.alignment_review.confirmed = false;
    app.alignment_review.reference_choice = None;
    app.alignment_review.target_choices.clear();
    app.alignment_review.invalidate(Phase::Stale);
}
pub(crate) fn source_changed(app: &mut EditorApp) {
    selection_changed(app);
}
pub fn can_start(app: &EditorApp) -> bool {
    let review = &app.alignment_review;
    !review.is_busy()
        && review.confirmed
        && review.reference_choice.is_some_and(|reference| {
            identity::eligible_targets(app, reference, &review.target_choices)
        })
}
pub fn start(app: &mut EditorApp, ctx: &Context) -> bool {
    update(app, ctx);
    if !can_start(app) {
        return false;
    }
    let review = &app.alignment_review;
    let stamp = match identity::Stamp::capture_targets(
        app,
        review.reference_choice.unwrap(),
        &review.target_choices,
        &review.selection_owner,
    ) {
        Ok(s) => Arc::new(s),
        Err(_) => return false,
    };
    let input = |source: &identity::Source| worker::Input {
        path: source.path.clone(),
        stream: source.global_index,
        crop: source.crop.clone(),
    };
    let request = worker::Request {
        reference: input(&stamp.reference),
        targets: stamp.targets.iter().map(input).collect(),
    };
    let review = &mut app.alignment_review;
    review.invalidate(Phase::Idle);
    match worker::Worker::spawn(request, Arc::clone(&review.repaint)) {
        Ok(worker) => {
            review.worker = Some(worker);
            review.active = Some(stamp);
            review.phase = Phase::Analyzing;
            review.error = None;
            ctx.request_repaint();
            true
        }
        Err(error) => {
            review.phase = Phase::Failed;
            review.error = Some(error);
            false
        }
    }
}
fn current(app: &EditorApp) -> bool {
    let review = &app.alignment_review;
    review.confirmed
        && review.active.as_ref().is_some_and(|stamp| {
            review.reference_choice == Some(stamp.reference.clip.id)
                && stamp
                    .targets
                    .iter()
                    .map(|s| s.clip.id)
                    .eq(review.target_choices.iter().copied())
                && stamp.current(app, &review.selection_owner)
        })
}
fn audition_allowed(app: &EditorApp) -> bool {
    !crate::transcription_review::transcripts::span_review::owns_audition(app)
        && !crate::transcription_review::transcripts::reviewed_cut::owns_audition(app)
        && !app.is_recorder_open()
        && !app.is_placing_narration()
        && app.preview.is_none()
        && !app.has_open_live_edit()
}
fn window(stamp: &identity::Stamp, report: &worker::Report) -> Option<Range<Time>> {
    let base = i128::from(stamp.reference.clip.start.ticks())
        + i128::from(report.reference_origin.ticks())
        - i128::from(stamp.reference.clip.source_in.ticks());
    let start = base + i128::try_from(report.estimate.reference_overlap_start).ok()? * 44_100;
    let end = (base + i128::try_from(report.estimate.reference_overlap_end).ok()? * 44_100)
        .min(start + 7_056_000_000);
    let start = Time(i64::try_from(start).ok()?);
    let end = Time(i64::try_from(end).ok()?);
    (start >= Time::ZERO && end > start).then_some(start..end)
}
/// Called on both sides of every complete frame, including hidden drawers.
pub fn update(app: &mut EditorApp, ctx: &Context) {
    if app.alignment_review.active.is_some() && !current(app) {
        app.alignment_review.invalidate(Phase::Stale);
    }
    if app
        .alignment_review
        .audition_files
        .iter()
        .any(|(path, file)| !file.matches(path))
    {
        app.alignment_review.invalidate(Phase::Stale);
    }
    if app.alignment_review.output.is_some() && (!audition_allowed(app) || app.player.is_playing())
    {
        app.alignment_review.stop_audio();
    }
    let finished = app
        .alignment_review
        .worker
        .as_ref()
        .is_some_and(worker::Worker::is_finished);
    if finished {
        let mut worker = app.alignment_review.worker.take().unwrap();
        let result = worker.take_finished();
        if current(app) {
            let stamp = app.alignment_review.active.as_ref().unwrap();
            let result = result
                .unwrap_or_else(|| Err("audio alignment returned no result".into()))
                .and_then(|reports| {
                    let plan = movement::Plan::prepare_reports(stamp, &reports)
                        .map_err(|e| e.to_string())?;
                    let windows = reports
                        .iter()
                        .map(|report| window(stamp, report))
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(|| "audio alignment clock is not representable".to_owned())?;
                    Ok(Draft {
                        plan,
                        reports,
                        windows,
                        audition_target: 0,
                    })
                });
            match result {
                Ok(draft) => {
                    app.alignment_review.draft = Some(draft);
                    app.alignment_review.phase = Phase::Ready;
                }
                Err(error) => {
                    app.alignment_review.invalidate(Phase::Failed);
                    app.alignment_review.error = Some(error);
                }
            }
        }
    }
    let render_finished = app
        .alignment_review
        .render
        .as_ref()
        .is_some_and(audition::RenderJob::is_finished);
    if render_finished {
        let mut render = app.alignment_review.render.take().unwrap();
        let result = render.try_finish();
        if app
            .alignment_review
            .audition_files
            .iter()
            .any(|(path, file)| !file.matches(path))
        {
            app.alignment_review.invalidate(Phase::Stale);
        }
        if current(app)
            && audition_allowed(app)
            && app.alignment_review.requested_mode.is_some()
            && app.alignment_review.output.is_some()
        {
            match result {
                Some(Ok(pair)) => {
                    let pair = Arc::new(pair);
                    let review = &mut app.alignment_review;
                    if let (Some(output), Some(mode)) = (&mut review.output, review.requested_mode)
                    {
                        match output.start(Arc::clone(&pair), mode) {
                            Ok(()) => {
                                review.rendered = Some(pair);
                                review.error = None;
                            }
                            Err(error) => {
                                review.error = Some(error.to_string());
                                review.stop_audio();
                            }
                        }
                    }
                }
                Some(Err(error)) => {
                    app.alignment_review.error = Some(error.to_string());
                    app.alignment_review.stop_audio();
                }
                None => app.alignment_review.stop_audio(),
            }
        }
    }
    let review = &mut app.alignment_review;
    let playing = review.output.as_mut().is_some_and(|output| output.update());
    if review.is_busy() || playing {
        ctx.request_repaint_after(Duration::from_millis(20));
    }
}
pub fn can_apply(app: &EditorApp) -> bool {
    app.alignment_review.phase == Phase::Ready
        && !app.alignment_review.is_busy()
        && app.alignment_review.draft.is_some()
        && current(app)
}
pub fn apply(app: &mut EditorApp, ctx: &Context) -> bool {
    update(app, ctx);
    if !can_apply(app) {
        return false;
    }
    let stamp = Arc::clone(app.alignment_review.active.as_ref().unwrap());
    let draft = app.alignment_review.draft.take().unwrap();
    app.alignment_review.stop_audio();
    match movement::apply(
        app,
        &stamp,
        &draft.plan,
        &ct_i18n::tr("align-audio-apply"),
        |app| app.alignment_review.selection_owner.clone(),
    ) {
        Ok(_) => {
            app.alignment_review.active = None;
            app.alignment_review.phase = Phase::Applied;
            app.alignment_review.error = None;
            true
        }
        Err(error) => {
            app.alignment_review.invalidate(Phase::Stale);
            app.alignment_review.error = Some(error.to_string());
            false
        }
    }
}
fn audition_with(
    app: &mut EditorApp,
    ctx: &Context,
    mode: audition::Mode,
    open: impl FnOnce() -> Result<(ct_audio::AudioOutput, ct_audio::AudioSink), String>,
) -> bool {
    update(app, ctx);
    if !can_apply(app) || !audition_allowed(app) {
        return false;
    }
    app.player.pause();
    let review = &mut app.alignment_review;
    if review
        .audition_files
        .iter()
        .any(|(path, file)| !file.matches(path))
    {
        review.invalidate(Phase::Stale);
        return false;
    }
    if let (Some(output), Some(pair)) = (&mut review.output, &review.rendered) {
        return match output.start(Arc::clone(pair), mode) {
            Ok(()) => {
                review.error = None;
                review.requested_mode = Some(mode);
                true
            }
            Err(error) => {
                review.error = Some(error.to_string());
                false
            }
        };
    }
    // Capture the complete focused media inventory conservatively, including
    // potentially used sidechains. Missing unrelated entries can refuse audition;
    // this does not broaden analysis admission.
    let files = review
        .draft
        .as_ref()
        .unwrap()
        .plan
        .original
        .media
        .iter()
        .map(|item| {
            crate::transcription_review::worker::SourceSnapshot::capture(&item.path)
                .map(|file| (item.path.clone(), file))
        })
        .collect::<Result<Vec<_>, _>>();
    let files = match files {
        Ok(files) => files,
        Err(error) => {
            review.error = Some(error);
            return false;
        }
    };
    let result = open().and_then(|(output, sink)| {
        audition::Output::from_parts(output, sink).map_err(|e| e.to_string())
    });
    let output = match result {
        Ok(o) => o,
        Err(e) => {
            review.error = Some(e);
            return false;
        }
    };
    let draft = review.draft.as_ref().unwrap();
    let request = audition::RenderRequest {
        original: Arc::clone(&draft.plan.original),
        aligned: Arc::clone(&draft.plan.draft),
        window: draft.windows[draft.audition_target].clone(),
        rate: output.sample_rate(),
    };
    match audition::RenderJob::spawn(request, Arc::clone(&review.repaint)) {
        Ok(render) => {
            review.output = Some(output);
            review.render = Some(render);
            review.requested_mode = Some(mode);
            review.audition_files = files;
            review.error = None;
            ctx.request_repaint();
            true
        }
        Err(error) => {
            review.error = Some(error.to_string());
            false
        }
    }
}
fn audition(app: &mut EditorApp, ctx: &Context, mode: audition::Mode) -> bool {
    let supplied = app.alignment_review.supplied_output.take();
    let native = app.alignment_review.native_output_allowed;
    audition_with(app, ctx, mode, move || match supplied {
        Some(parts) => Ok(parts),
        None if native => ct_audio::open_default_output().map_err(|e| e.to_string()),
        None => Err("playback output is disabled for this editor".into()),
    })
}

#[cfg(test)]
pub(crate) mod tests;
