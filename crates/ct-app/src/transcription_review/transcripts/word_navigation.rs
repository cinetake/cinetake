//! Estimated original-word moments. No word end, interval or editing operation.
use super::*;

fn target(app: &EditorApp, id: TranscriptWordId) -> Option<Time> {
    if removal::pending(app).is_some() {
        return None;
    }
    let (stamp, _, segment) = current(app)?;
    let word = stamp.record.word(&id)?;
    if stamp.record.segment_ids.get(word.segment_index) != Some(&segment) {
        return None;
    }
    let source = stamp.record.word_point(&id).ok()?;
    point_time(authority::occurrence(app, &stamp.record)?, source)
}

/// First local timeline tick that reaches this moment. Admit the original point
/// inside the visible source trim before inversion; never snap an excluded word
/// to a clip boundary. This uses the same floor-scaled source clock as segments.
pub(super) fn point_time(clip: &ct_model::Clip, source: Time) -> Option<Time> {
    let speed = i128::from(clip.speed.ppm());
    let length = i128::from(clip.duration.ticks());
    if speed <= 0 || length <= 0 || clip.is_still() {
        return None;
    }
    let origin = i128::from(clip.source_in.ticks());
    let point = i128::from(source.ticks());
    let source_end = origin.checked_add(length.checked_mul(speed)?.div_euclid(1_000_000))?;
    i64::try_from(source_end).ok()?;
    i64::try_from(i128::from(clip.start.ticks()).checked_add(length)?).ok()?;
    if point < origin || point >= source_end {
        return None;
    }
    let numerator = point.checked_sub(origin)?.checked_mul(1_000_000)?;
    let offset = numerator.div_euclid(speed) + i128::from(numerator.rem_euclid(speed) != 0);
    if offset < 0 || offset >= length {
        return None;
    }
    let at = i128::from(clip.start.ticks()).checked_add(offset)?;
    i64::try_from(at).ok().map(Time)
}

pub(crate) fn can_seek(app: &EditorApp, id: TranscriptWordId) -> bool {
    target(app, id).is_some()
}

pub(crate) fn can_seek_selected(app: &EditorApp) -> bool {
    app.transcription_review
        .transcripts
        .word
        .is_some_and(|id| can_seek(app, id))
}

pub(crate) fn seek_selected(app: &mut EditorApp) -> bool {
    app.transcription_review
        .transcripts
        .word
        .is_some_and(|id| seek_word(app, id))
}

pub(crate) fn seek_word(app: &mut EditorApp, id: TranscriptWordId) -> bool {
    let Some(time) = target(app, id) else {
        return false;
    };
    let Some((stamp, pin, _)) = current(app) else {
        return false;
    };
    // Like segment seek, explicit invocation rechecks the verified file snapshot.
    // No model, hash worker, decode or output device is opened by this action.
    if !pin.snapshot().matches(&stamp.media.path) {
        app.transcription_review.transcripts.revoke();
        return false;
    }
    app.player.pause();
    app.state.playhead = time;
    app.transcription_review.transcripts.word = Some(id);
    true
}

#[cfg(test)]
mod tests;
