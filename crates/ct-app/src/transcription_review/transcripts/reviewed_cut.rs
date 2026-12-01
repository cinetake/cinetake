//! Explicit manual range review. Estimated word moments never supply cut ends.
use super::*;
use crate::transcription_review::worker::SourceSnapshot;
use ct_model::{Clip, Project};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

mod audition;
mod frame_step;
mod panel;
mod plan;
mod range_preview;
mod visual_preview;
pub(crate) use panel::show_window;
pub(crate) use range_preview::{can_clear_preview, can_preview, clear_preview, preview};

#[derive(Clone, Copy)]
pub(crate) enum Boundary {
    Start,
    End,
}

#[derive(Clone)]
struct Capture {
    stamp: authority::Stamp,
    pin: Arc<verification::SourcePin>,
    project: Arc<Project>,
    clip: Clip,
    words: Option<word_selection::Selection>,
}
impl Capture {
    fn from_app(app: &EditorApp) -> Option<Self> {
        let (stamp, _, _) = super::current(app)?;
        let pin = Arc::clone(&app.transcription_review.transcripts.verified.as_ref()?.1);
        let value = Self {
            stamp: stamp.clone(),
            pin,
            project: Arc::new(app.root_project().clone()),
            clip: authority::occurrence(app, &stamp.record)?.clone(),
            words: word_marks::selection(app),
        };
        value.current(app).then_some(value)
    }
    fn current(&self, app: &EditorApp) -> bool {
        app.doc.editor.path().is_empty()
            && !app.has_open_live_edit()
            && authority::idle(app)
            && removal::pending(app).is_none()
            && self.stamp.current(app)
            && app.root_project() == self.project.as_ref()
            && authority::occurrence(app, &self.stamp.record) == Some(&self.clip)
            && word_marks::allows_cut(app)
            && word_marks::selection(app) == self.words
            && app
                .transcription_review
                .transcripts
                .verified
                .as_ref()
                .is_some_and(|(_, pin)| Arc::ptr_eq(pin, &self.pin))
            && self.pin.snapshot().matches(&self.stamp.media.path)
    }
    fn source_current(&self) -> bool {
        self.pin
            .verify(&self.stamp.media.path, &AtomicBool::new(false))
            .is_ok()
    }
}

struct AudioAuthority {
    capture: Capture,
    files: Vec<(PathBuf, SourceSnapshot)>,
}
impl AudioAuthority {
    fn capture(capture: Capture) -> Option<Self> {
        let files = capture
            .project
            .media
            .iter()
            .map(|item| {
                SourceSnapshot::capture(&item.path).map(|snapshot| (item.path.clone(), snapshot))
            })
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        Some(Self { capture, files })
    }
    fn current(&self, app: &EditorApp) -> bool {
        self.capture.current(app)
            && self
                .files
                .iter()
                .all(|(path, snapshot)| snapshot.matches(path))
    }
}

pub(super) struct State {
    opened: bool,
    capture: Option<Capture>,
    start: Option<Time>,
    end: Option<Time>,
    context_ms: u32,
    confirmed: bool,
    plan: Option<plan::Plan>,
    preview: Option<span_review::ownership::RangeOwner>,
    visual: visual_preview::Session,
    error: Option<&'static str>,
    audio: audition::Session,
    active_audio: Option<AudioAuthority>,
    supplied: Option<(ct_audio::AudioOutput, ct_audio::AudioSink)>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            opened: false,
            capture: None,
            start: None,
            end: None,
            context_ms: 250,
            confirmed: false,
            plan: None,
            preview: None,
            visual: Default::default(),
            error: None,
            audio: Default::default(),
            active_audio: None,
            supplied: None,
        }
    }
}
impl State {
    pub(super) fn revoke(&mut self) {
        self.opened = false;
        self.capture = None;
        self.plan = None;
        self.confirmed = false;
        self.active_audio = None;
        self.supplied = None;
        self.audio.stop();
        self.visual.stop();
        // Restoring a still-owned timeline range requires the live app; update
        // or explicit close retires this custody without touching another owner.
    }
    fn replan(&mut self) {
        self.visual.stop();
        self.audio.stop();
        self.active_audio = None;
        self.confirmed = false;
        self.plan = None;
        self.error = None;
        if let (Some(capture), Some(start), Some(end)) = (&self.capture, self.start, self.end) {
            match plan::prepare(
                &capture.project,
                capture.clip.id,
                &capture.stamp.record,
                start..end,
            ) {
                Ok(plan) => self.plan = Some(plan),
                Err(error) => self.error = Some(error_key(&error)),
            }
        }
    }
}

fn state(app: &EditorApp) -> &State {
    &app.transcription_review.transcripts.cut
}
fn state_mut(app: &mut EditorApp) -> &mut State {
    &mut app.transcription_review.transcripts.cut
}
fn current(app: &EditorApp) -> bool {
    state(app).opened
        && state(app)
            .capture
            .as_ref()
            .is_some_and(|capture| capture.current(app))
}
fn other_audio(app: &EditorApp) -> bool {
    app.alignment_review.owns_audition() || span_review::owns_audition(app)
}
pub(crate) fn owns_audition(app: &EditorApp) -> bool {
    state(app).audio.busy()
}
pub(crate) fn can_open(app: &EditorApp) -> bool {
    app.doc.editor.path().is_empty()
        && !app.has_open_live_edit()
        && !state(app).opened
        && !owns_audition(app)
        && !state(app).visual.busy()
        && !other_audio(app)
        && removal::pending(app).is_none()
        && super::current(app).is_some()
        && word_marks::allows_cut(app)
}
pub(crate) fn open(app: &mut EditorApp) -> bool {
    if !can_open(app) {
        return false;
    }
    let Some(capture) = Capture::from_app(app) else {
        return false;
    };
    if !capture.source_current() {
        return false;
    }
    clear_preview(app);
    app.player.pause();
    let review = state_mut(app);
    review.audio = Default::default();
    review.opened = true;
    review.capture = Some(capture);
    review.start = None;
    review.end = None;
    review.context_ms = (plan::DEFAULT_CONTEXT.ticks() / Time::from_millis(1).ticks()) as u32;
    review.confirmed = false;
    review.plan = None;
    review.error = None;
    true
}
pub(crate) fn close(app: &mut EditorApp) {
    clear_preview(app);
    state_mut(app).revoke();
}
pub(crate) fn set_boundary(app: &mut EditorApp, which: Boundary, value: Time) -> bool {
    if !current(app) {
        return false;
    }
    let field = match which {
        Boundary::Start => state(app).start,
        Boundary::End => state(app).end,
    };
    if field == Some(value) {
        return false;
    }
    clear_preview(app);
    let review = state_mut(app);
    match which {
        Boundary::Start => review.start = Some(value),
        Boundary::End => review.end = Some(value),
    }
    review.replan();
    true
}
pub(crate) fn use_playhead(app: &mut EditorApp, which: Boundary) -> bool {
    let at = app.state.playhead;
    set_boundary(app, which, at)
}
pub(crate) fn set_context(app: &mut EditorApp, millis: u32) -> bool {
    if !current(app) || millis > 1000 || state(app).context_ms == millis {
        return false;
    }
    let review = state_mut(app);
    review.context_ms = millis;
    review.visual.stop();
    review.confirmed = false;
    review.audio.stop();
    review.active_audio = None;
    true
}
fn window(app: &EditorApp) -> Option<Range<Time>> {
    state(app)
        .plan
        .as_ref()?
        .audition_window(Time::from_millis(i64::from(state(app).context_ms)))
        .ok()
}
pub(crate) fn confirm(app: &mut EditorApp, value: bool) -> bool {
    if !current(app) || state(app).confirmed == value {
        return false;
    }
    if value
        && (state(app).plan.is_none()
            || window(app).is_none()
            || owns_audition(app)
            || other_audio(app))
    {
        return false;
    }
    state_mut(app).confirmed = value;
    true
}
fn can_apply(app: &EditorApp) -> bool {
    current(app)
        && state(app).confirmed
        && state(app).plan.is_some()
        && window(app).is_some()
        && !owns_audition(app)
        && !other_audio(app)
}
fn can_audition(app: &EditorApp) -> bool {
    current(app)
        && window(app).is_some()
        && !owns_audition(app)
        && !other_audio(app)
        && (state(app).supplied.is_some() || app.alignment_review.native_output_allowed())
}
pub(crate) struct PanelView {
    pub can_preview_pictures: bool,
    pub can_stop_pictures: bool,
    pub pictures_retiring: bool,
    pub pictures_audio_reactive: bool,
    pub selected_text: Vec<String>,
    pub can_preview: bool,
    pub can_clear_preview: bool,
    pub start: Option<Time>,
    pub end: Option<Time>,
    pub context_ms: u32,
    pub confirmed: bool,
    pub affected_clips: usize,
    pub affected_tracks: usize,
    pub can_audition: bool,
    pub can_apply: bool,
    pub can_stop: bool,
    pub status: Option<&'static str>,
    pub error: Option<&'static str>,
}
pub(crate) fn panel_view(app: &EditorApp) -> Option<PanelView> {
    if !current(app) {
        return None;
    }
    let review = state(app);
    let error = review.error.or_else(|| {
        (review.plan.is_some() && window(app).is_none()).then_some("transcript-cut-window-limit")
    });
    let status = match review.audio.phase() {
        audition::Phase::Idle => None,
        audition::Phase::Rendering => Some("transcript-span-rendering"),
        audition::Phase::Playing => Some("transcript-span-playing"),
        audition::Phase::Cancelling => Some("transcript-span-cancelling"),
        audition::Phase::Stopped => Some("transcript-span-stopped"),
        audition::Phase::Finished => Some("transcript-span-finished"),
        audition::Phase::Failed => Some("transcript-cut-audio-failed"),
    };
    Some(PanelView {
        can_preview_pictures: visual_preview::can_start(app),
        can_stop_pictures: review.visual.visible(),
        pictures_retiring: review.visual.busy() && !review.visual.visible(),
        pictures_audio_reactive: app.root_project().uses_audio_levels(),
        can_preview: can_preview(app),
        can_clear_preview: can_clear_preview(app),
        selected_text: review
            .capture
            .as_ref()
            .and_then(|c| c.words.as_ref())
            .map(|s| s.spans.iter().map(|s| s.text.clone()).collect())
            .unwrap_or_default(),
        start: review.start,
        end: review.end,
        context_ms: review.context_ms,
        confirmed: review.confirmed,
        affected_clips: review.plan.as_ref().map_or(0, |p| p.affected_clips),
        affected_tracks: review.plan.as_ref().map_or(0, |p| p.affected_tracks),
        can_audition: can_audition(app),
        can_apply: can_apply(app),
        can_stop: owns_audition(app),
        status,
        error,
    })
}
pub(crate) fn audition(app: &mut EditorApp, ctx: &Context, after: bool) -> bool {
    super::update(app, ctx);
    if !can_audition(app) {
        return false;
    }
    let capture = state(app).capture.as_ref().unwrap().clone();
    if !capture.source_current() {
        state_mut(app).revoke();
        return false;
    }
    let Some(active) = AudioAuthority::capture(capture.clone()) else {
        state_mut(app).error = Some("transcript-cut-audio-failed");
        return false;
    };
    let mut changed = capture.project.as_ref().clone();
    // This is the isolated audition project, never a cached write to the document.
    changed.timeline = state(app).plan.as_ref().unwrap().after.clone();
    let window = window(app).unwrap();
    let parts = match state_mut(app).supplied.take() {
        Some(parts) => Ok(parts),
        None if app.alignment_review.native_output_allowed() => {
            ct_audio::open_default_output().map_err(|_| ())
        }
        None => Err(()),
    };
    let Ok((output, sink)) = parts else {
        state_mut(app).error = Some("transcript-cut-audio-failed");
        return false;
    };
    app.player.pause();
    let version = if after {
        audition::Version::After
    } else {
        audition::Version::Before
    };
    let result = state_mut(app).audio.start(
        Arc::clone(&capture.project),
        Arc::new(changed),
        window,
        Arc::clone(&capture.pin),
        output,
        sink,
        version,
        ctx,
    );
    match result {
        Ok(()) => {
            state_mut(app).active_audio = Some(active);
            true
        }
        Err(()) => {
            state_mut(app).error = Some("transcript-cut-audio-failed");
            false
        }
    }
}
pub(crate) fn stop(app: &mut EditorApp) {
    let review = state_mut(app);
    review.audio.stop();
    review.active_audio = None;
}
pub(super) fn update(app: &mut EditorApp, ctx: &Context) {
    visual_preview::update(app, ctx);
    if state(app).opened && !current(app) {
        state_mut(app).revoke();
    }
    if !current(app) {
        clear_preview(app);
    }
    let fresh = state(app)
        .active_audio
        .as_ref()
        .is_some_and(|active| active.current(app))
        && current(app)
        && !app.player.is_playing()
        && !other_audio(app);
    if owns_audition(app) {
        state_mut(app).audio.poll(fresh, ctx);
    }
    if !owns_audition(app) {
        state_mut(app).active_audio = None;
    }
}
pub(super) fn is_open(app: &EditorApp) -> bool {
    state(app).opened
}

pub(crate) fn apply(app: &mut EditorApp, ctx: &Context) -> bool {
    super::update(app, ctx);
    if !can_apply(app) {
        return false;
    }
    if !state(app).capture.as_ref().unwrap().source_current() {
        state_mut(app).revoke();
        return false;
    }
    app.finish_live_edit();
    super::update(app, ctx);
    if !can_apply(app) {
        return false;
    }
    let capture = state(app).capture.as_ref().unwrap().clone();
    let Some(range) = state(app).start.zip(state(app).end).map(|(a, b)| a..b) else {
        return false;
    };
    let fresh = match plan::prepare(
        app.root_project(),
        capture.clip.id,
        &capture.stamp.record,
        range.clone(),
    ) {
        Ok(plan) => plan,
        Err(error) => {
            let review = state_mut(app);
            review.plan = None;
            review.confirmed = false;
            review.error = Some(error_key(&error));
            return false;
        }
    };
    if state(app).plan.as_ref() != Some(&fresh)
        || !capture.current(app)
        || !capture.source_current()
    {
        state_mut(app).revoke();
        return false;
    }
    let cut_start = fresh.range.start;
    let expected_after = fresh.after;
    let expected = Arc::clone(&capture.project);
    let pin = Arc::clone(&capture.pin);
    let path = capture.stamp.media.path.clone();
    let result =
        app.doc
            .editor
            .apply_root_edit(&ct_i18n::tr("transcript-cut-apply"), move |project| {
                if project != expected.as_ref() || !pin.snapshot().matches(&path) {
                    return Err(EditError::Nothing);
                }
                project
                    .timeline
                    .delete_range(range.start, range.end, None, true)?;
                if project.timeline != expected_after {
                    return Err(EditError::Nothing);
                }
                Ok(())
            });
    match result {
        Ok(()) => {
            // Apply deliberately clears the range in the new timeline. Do not
            // restore an old pre-cut range on close, update or later Undo.
            state_mut(app).preview = None;
            app.preview = None;
            app.player.pause();
            app.state.preview_time = None;
            app.state.timeline.range = None;
            app.state.playhead = cut_start;
            app.prune_selection();
            span_review::stop(app);
            app.transcription_review.transcripts.revoke();
            app.transcription_review
                .invalidate(super::super::Phase::Stale);
            true
        }
        Err(error) => {
            app.notify_edit_error(&error);
            false
        }
    }
}
fn error_key(error: &plan::Error) -> &'static str {
    match error {
        plan::Error::InvalidRecord | plan::Error::SourceMismatch => "transcript-cut-source-refused",
        plan::Error::UnsupportedClip => "transcript-cut-ordinary-root",
        plan::Error::Locked => "transcript-cut-locked",
        plan::Error::RangeTooLong => "transcript-cut-window-limit",
        plan::Error::Model(_) => "transcript-cut-linked-refused",
        _ => "transcript-cut-bounds-refused",
    }
}
#[cfg(test)]
pub(crate) fn set_audition_output(
    app: &mut EditorApp,
    output: ct_audio::AudioOutput,
    sink: ct_audio::AudioSink,
) -> bool {
    if owns_audition(app) || other_audio(app) || state(app).supplied.is_some() {
        return false;
    }
    output.set_paused(true);
    state_mut(app).supplied = Some((output, sink));
    true
}

#[cfg(test)]
mod tests;
