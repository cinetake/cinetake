//! Explicit review and application of one fresh quiet-section suggestion.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutError {
    Stale,
    Range,
    Locked,
    Fragment,
}

impl CutError {
    pub fn key(self) -> &'static str {
        match self {
            Self::Stale => "silence-cut-stale",
            Self::Range => "silence-cut-range",
            Self::Locked => "silence-cut-locked",
            Self::Fragment => "silence-cut-fragment",
        }
    }
}

pub(super) fn ensure_fresh(app: &EditorApp) -> Result<(), CutError> {
    let review = &app.silence_review;
    if review.phase != Phase::Ready
        || review
            .job
            .as_ref()
            .is_none_or(|job| Some(&job.stamp) != identity::current(app).as_ref())
    {
        return Err(CutError::Stale);
    }
    Ok(())
}

pub(super) fn draft(app: &EditorApp) -> Result<(Range<Time>, Range<Time>), CutError> {
    ensure_fresh(app)?;
    let review = &app.silence_review;
    let (start, end) = app.state.timeline.range.ok_or(CutError::Range)?;
    if start < Time::ZERO || start >= end {
        return Err(CutError::Range);
    }
    let mut candidates = review
        .ranges
        .iter()
        .filter(|candidate| candidate.start <= start && end <= candidate.end);
    let bounds = candidates.next().ok_or(CutError::Range)?;
    if candidates.next().is_some() {
        return Err(CutError::Range);
    }
    Ok((start..end, bounds.clone()))
}

/// Preview eligibility is metadata-only; linked-track constraints still belong
/// to the existing atomic model transaction.
pub fn current_cut(app: &EditorApp) -> Result<Range<Time>, CutError> {
    let (range, _) = draft(app)?;
    source_unlocked(app)?;
    check_outside(&app.project().timeline, &range)?;
    Ok(range)
}

pub(super) fn source_unlocked(app: &EditorApp) -> Result<(), CutError> {
    let timeline = &app.project().timeline;
    let at = timeline
        .find(*app.state.selection.first().ok_or(CutError::Stale)?)
        .ok_or(CutError::Stale)?;
    if app.doc.editor.is_scope_locked() || timeline.tracks[at.track].locked {
        return Err(CutError::Locked);
    }
    Ok(())
}

pub(super) fn check_outside(
    timeline: &ct_model::Timeline,
    range: &Range<Time>,
) -> Result<(), CutError> {
    // General range cuts discard fragments shorter than the model minimum.
    // An explicit reviewed cut must not also discard content outside its range.
    let short_outside = timeline
        .tracks
        .iter()
        .filter(|track| !track.locked)
        .flat_map(|track| &track.clips)
        .any(|clip| {
            let short_head = clip.start < range.start
                && range.start < clip.end()
                && range.start - clip.start < ct_model::timeline::MIN_CLIP_DURATION;
            let short_tail = clip.start < range.end
                && range.end < clip.end()
                && clip.end() - range.end < ct_model::timeline::MIN_CLIP_DURATION;
            short_head || short_tail
        });
    if short_outside {
        return Err(CutError::Fragment);
    }
    Ok(())
}

/// Bounds remain editable when a lock or a too-short outside piece blocks Apply.
pub fn review_bounds(app: &EditorApp) -> Option<Range<Time>> {
    draft(app).ok().map(|(_, bounds)| bounds)
}

pub fn adjust(app: &mut EditorApp, start: bool, time: Time) -> bool {
    let Ok((range, bounds)) = draft(app) else {
        return false;
    };
    let next = if start {
        time..range.end
    } else {
        range.start..time
    };
    if next == range || next.start >= next.end || next.start < bounds.start || next.end > bounds.end
    {
        return false;
    }
    app.state.timeline.range = Some((next.start, next.end));
    true
}

pub fn apply(app: &mut EditorApp) {
    if let Err(error) = current_cut(app) {
        app.notify(ct_i18n::tr(error.key()), true);
        return;
    }
    // Finish a prior gesture as its own step, then recheck the complete identity
    // and draft. Never carry a pre-flush time range into an edit unchecked.
    app.finish_live_edit();
    let range = match current_cut(app) {
        Ok(range) => range,
        Err(error) => {
            app.notify(ct_i18n::tr(error.key()), true);
            return;
        }
    };
    if app
        .edit(&ct_i18n::tr("silence-cut-apply"), |project| {
            project
                .timeline
                .delete_range(range.start, range.end, None, true)
        })
        .is_none()
    {
        return;
    }
    app.preview = None;
    app.player.pause();
    app.state.preview_time = None;
    app.state.timeline.range = None;
    app.state.playhead = range.start;
    app.prune_selection();
    app.silence_review.invalidate(Phase::Stale);
}
