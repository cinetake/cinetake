//! Session-only source-segment envelope and explicitly requested root-mix audition.
use super::*;
use crate::alignment_review::audition as mix;
use ct_model::Clip;
use std::sync::atomic::AtomicBool;

pub(super) mod ownership;
mod render;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Phase {
    #[default]
    Idle,
    Rendering,
    Playing,
    Cancelling,
    Stopped,
    Finished,
    Stale,
    Failed,
}

#[derive(Clone)]
struct Marks {
    stamp: authority::Stamp,
    clip: Clip,
    first: Option<TranscriptSegmentId>,
    last: Option<TranscriptSegmentId>,
}
impl Marks {
    fn current(&self, app: &EditorApp) -> bool {
        app.doc.editor.path().is_empty()
            && !app.has_open_live_edit()
            && self.stamp.current(app)
            && authority::occurrence(app, &self.stamp.record) == Some(&self.clip)
    }
}

#[derive(Default)]
pub(crate) struct State {
    marks: Option<Marks>,
    preview: Option<ownership::RangeOwner>,
    render: Option<render::Pending>,
    active: Option<render::Authority>,
    output: Option<mix::Output>,
    supplied: Option<(ct_audio::AudioOutput, ct_audio::AudioSink)>,
    phase: Phase,
}
impl State {
    /// Metadata removal keeps the displayed range but relinquishes its restoration.
    pub(super) fn forget_preview(&mut self) {
        self.preview = None;
    }

    pub(super) fn revoke(&mut self) {
        self.marks = None;
        self.supplied = None;
        self.stop_audio(Phase::Stale);
        // Restoration needs the live app owner; the global update performs it.
    }
    fn stop_audio(&mut self, phase: Phase) {
        if let Some(output) = &mut self.output {
            output.stop();
        }
        self.output = None;
        self.active = None;
        if let Some(render) = &mut self.render {
            render.cancel();
        }
        self.phase = phase;
    }
}

fn selection(app: &EditorApp) -> Option<(&authority::Stamp, &Clip, TranscriptSegmentId)> {
    if !app.doc.editor.path().is_empty() || app.has_open_live_edit() {
        return None;
    }
    let (stamp, _, selected) = super::current(app)?;
    let clip = authority::occurrence(app, &stamp.record)?;
    Some((stamp, clip, selected))
}

pub(crate) fn can_mark_start(app: &EditorApp) -> bool {
    selection(app).is_some()
}
pub(crate) fn can_mark_end(app: &EditorApp) -> bool {
    selection(app).is_some()
}
fn mark(app: &mut EditorApp, start: bool) -> bool {
    let Some((stamp, clip, selected)) = selection(app) else {
        return false;
    };
    let mut next = Marks {
        stamp: stamp.clone(),
        clip: clip.clone(),
        first: Some(selected),
        last: Some(selected),
    };
    if let Some(old) = &app.transcription_review.transcripts.span.marks
        && old.current(app)
    {
        if start {
            next.last = old.last;
        } else {
            next.first = old.first;
        }
    }
    let changed = app
        .transcription_review
        .transcripts
        .span
        .marks
        .as_ref()
        .is_none_or(|old| !old.current(app) || old.first != next.first || old.last != next.last);
    if changed {
        app.transcription_review.transcripts.caption_append.revoke();
    }
    clear_preview(app);
    let state = &mut app.transcription_review.transcripts.span;
    state.stop_audio(Phase::Idle);
    state.marks = Some(next);
    true
}
pub(crate) fn mark_start(app: &mut EditorApp) -> bool {
    mark(app, true)
}
pub(crate) fn mark_end(app: &mut EditorApp) -> bool {
    mark(app, false)
}
/// Presence is intentionally unfiltered so another review cannot treat stale marks
/// as a request to fall back to the currently selected segment.
pub(super) fn has_marks(app: &EditorApp) -> bool {
    app.transcription_review.transcripts.span.marks.is_some()
}

pub(crate) fn markers(
    app: &EditorApp,
) -> (Option<TranscriptSegmentId>, Option<TranscriptSegmentId>) {
    app.transcription_review
        .transcripts
        .span
        .marks
        .as_ref()
        .filter(|marks| marks.current(app))
        .map_or((None, None), |marks| (marks.first, marks.last))
}
/// Pure model/owner checks; no file metadata, hashing or device work.
pub(crate) fn summary(app: &EditorApp) -> Option<range::Proposal> {
    let marks = app.transcription_review.transcripts.span.marks.as_ref()?;
    if !marks.current(app) {
        return None;
    }
    range::propose(&marks.stamp.record, marks.first?, marks.last?, &marks.clip).ok()
}
pub(crate) fn can_preview(app: &EditorApp) -> bool {
    summary(app).is_some()
}
fn source_current(app: &EditorApp) -> bool {
    app.transcription_review
        .transcripts
        .verified
        .as_ref()
        .is_some_and(|(stamp, pin)| {
            pin.verify(&stamp.media.path, &AtomicBool::new(false))
                .is_ok()
        })
}
pub(crate) fn preview(app: &mut EditorApp) -> bool {
    let Some(proposal) = summary(app) else {
        return false;
    };
    if !source_current(app) {
        app.transcription_review.transcripts.revoke();
        clear_preview(app);
        return false;
    }
    reviewed_cut::clear_preview(app);
    clear_preview(app);
    let owner = ownership::RangeOwner::capture(app, proposal.timeline);
    app.state.timeline.range = Some(owner.displayed());
    app.transcription_review.transcripts.span.preview = Some(owner);
    true
}
pub(crate) fn can_clear_preview(app: &EditorApp) -> bool {
    app.transcription_review.transcripts.span.preview.is_some()
}
pub(crate) fn clear_preview(app: &mut EditorApp) {
    if let Some(owner) = app.transcription_review.transcripts.span.preview.take() {
        owner.restore(app);
    }
}

fn window(app: &EditorApp) -> Option<std::ops::Range<Time>> {
    let proposal = summary(app)?;
    let marks = app.transcription_review.transcripts.span.marks.as_ref()?;
    let clip_start = i128::from(marks.clip.start.ticks());
    let clip_end = clip_start.checked_add(i128::from(marks.clip.duration.ticks()))?;
    let context = i128::from(Time::from_millis(250).ticks());
    let start = (i128::from(proposal.timeline.start.ticks()) - context).max(clip_start);
    let end = (i128::from(proposal.timeline.end.ticks()) + context).min(clip_end);
    if start < 0 || start >= end || end - start > i128::from(Time::from_millis(10_000).ticks()) {
        return None;
    }
    Some(Time(i64::try_from(start).ok()?)..Time(i64::try_from(end).ok()?))
}
pub(crate) fn owns_audition(app: &EditorApp) -> bool {
    let state = &app.transcription_review.transcripts.span;
    state.render.is_some() || state.output.is_some()
}
pub(crate) fn can_audition(app: &EditorApp) -> bool {
    let state = &app.transcription_review.transcripts.span;
    !owns_audition(app)
        && !reviewed_cut::owns_audition(app)
        && !app.alignment_review.owns_audition()
        && (state.supplied.is_some() || app.alignment_review.native_output_allowed())
        && window(app).is_some()
}
/// Test/embedding injection only transfers the explicitly supplied owner; it
/// opens no device and cannot replace an active audition from either surface.
#[cfg(test)]
pub(crate) fn set_audition_output(
    app: &mut EditorApp,
    output: ct_audio::AudioOutput,
    sink: ct_audio::AudioSink,
) -> bool {
    let cut_busy = reviewed_cut::owns_audition(app);
    let state = &mut app.transcription_review.transcripts.span;
    if state.render.is_some()
        || state.output.is_some()
        || state.supplied.is_some()
        || cut_busy
        || app.alignment_review.owns_audition()
    {
        return false;
    }
    output.set_paused(true);
    state.supplied = Some((output, sink));
    true
}
pub(crate) fn audition(app: &mut EditorApp, ctx: &Context) -> bool {
    super::update(app, ctx);
    if !can_audition(app) {
        return false;
    }
    if !source_current(app) {
        app.transcription_review.transcripts.revoke();
        clear_preview(app);
        return false;
    }
    let capture = match render::Authority::capture(app) {
        Ok(capture) => capture,
        Err(()) => {
            app.transcription_review.transcripts.span.phase = Phase::Failed;
            return false;
        }
    };
    let window = window(app).unwrap();
    // Explicit action only. Headless construction never reaches native opening.
    let parts = match app.transcription_review.transcripts.span.supplied.take() {
        Some(parts) => Ok(parts),
        None if app.alignment_review.native_output_allowed() => {
            ct_audio::open_default_output().map_err(|_| ())
        }
        None => Err(()),
    };
    let output = match parts
        .and_then(|(output, sink)| mix::Output::from_parts(output, sink).map_err(|_| ()))
    {
        Ok(output) => output,
        Err(()) => {
            app.transcription_review.transcripts.span.phase = Phase::Failed;
            return false;
        }
    };
    app.player.pause();
    match render::Pending::spawn(capture, window, output.sample_rate(), ctx) {
        Ok(render) => {
            let state = &mut app.transcription_review.transcripts.span;
            state.output = Some(output);
            state.render = Some(render);
            state.phase = Phase::Rendering;
            ctx.request_repaint();
            true
        }
        Err(()) => {
            app.transcription_review.transcripts.span.phase = Phase::Failed;
            false
        }
    }
}
pub(crate) fn can_stop(app: &EditorApp) -> bool {
    owns_audition(app)
}
pub(crate) fn stop(app: &mut EditorApp) {
    app.transcription_review
        .transcripts
        .span
        .stop_audio(Phase::Stopped);
}
pub(crate) fn status(app: &EditorApp) -> Phase {
    let state = &app.transcription_review.transcripts.span;
    if state
        .render
        .as_ref()
        .is_some_and(render::Pending::is_cancelled)
    {
        Phase::Cancelling
    } else {
        state.phase
    }
}

pub(super) fn update(app: &mut EditorApp, ctx: &Context) {
    let state = &app.transcription_review.transcripts.span;
    let stale = state
        .marks
        .as_ref()
        .is_some_and(|marks| !marks.current(app))
        || state
            .active
            .as_ref()
            .is_some_and(|active| !active.current(app))
        || state
            .render
            .as_ref()
            .is_some_and(|render| !render.current(app));
    if stale {
        app.transcription_review.transcripts.span.revoke();
    }
    if app.transcription_review.transcripts.span.marks.is_none() {
        clear_preview(app);
    }
    if owns_audition(app)
        && (app.player.is_playing()
            || app.alignment_review.owns_audition()
            || reviewed_cut::owns_audition(app))
    {
        stop(app);
    }
    let finished = app
        .transcription_review
        .transcripts
        .span
        .render
        .as_ref()
        .is_some_and(render::Pending::is_finished);
    if finished {
        let mut pending = app
            .transcription_review
            .transcripts
            .span
            .render
            .take()
            .unwrap();
        let result = pending.finish();
        match result {
            Some(Ok((pair, active)))
                if active.current(app)
                    && app.transcription_review.transcripts.span.output.is_some()
                    && !app.player.is_playing()
                    && !app.alignment_review.owns_audition() =>
            {
                let state = &mut app.transcription_review.transcripts.span;
                if state
                    .output
                    .as_mut()
                    .unwrap()
                    .start(Arc::new(pair), mix::Mode::Original)
                    .is_ok()
                {
                    state.active = Some(active);
                    state.phase = Phase::Playing;
                } else {
                    state.stop_audio(Phase::Failed);
                }
            }
            _ => {
                let state = &mut app.transcription_review.transcripts.span;
                let phase = if pending.is_cancelled() {
                    state.phase
                } else {
                    Phase::Failed
                };
                state.stop_audio(phase);
            }
        }
    }
    let state = &mut app.transcription_review.transcripts.span;
    if let Some(output) = &mut state.output
        && state.render.is_none()
        && !output.update()
    {
        state.stop_audio(Phase::Finished);
    }
    if state.render.is_some() || state.output.is_some() {
        ctx.request_repaint_after(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests;
