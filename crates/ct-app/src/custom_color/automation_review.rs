//! Adopt an already-parsed approved effect into the ordinary local human review.
use super::*;

/// Strong runtime ownership of one opened draft, never a reusable clip counter.
#[derive(Clone, Debug)]
pub(crate) struct ReviewHandle(Arc<()>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReviewError {
    Busy,
    NotFound,
    Locked,
    InvalidTarget,
    InvalidEffect,
}

/// The caller supplies retained, already-parsed data; this bridge performs no
/// file access, shader admission, Preview, Apply, selection, seek or live finish.
pub(crate) fn open_review(
    app: &mut EditorApp,
    clip: ClipId,
    effect: CustomColorEffect,
) -> Result<ReviewHandle, ReviewError> {
    if app.custom_color.is_open() {
        return Err(ReviewError::Busy);
    }
    if app.state.selection.as_slice() != [clip] {
        return Err(ReviewError::InvalidTarget);
    }
    if clip.0 == 0 {
        return Err(ReviewError::NotFound);
    }
    let mut matching = app.project().timeline.tracks.iter().flat_map(|track| {
        track
            .clips
            .iter()
            .filter(move |candidate| candidate.id == clip)
            .map(move |candidate| (track.locked, candidate))
    });
    let (locked, target) = matching.next().ok_or(ReviewError::NotFound)?;
    if matching.next().is_some() {
        return Err(ReviewError::InvalidTarget);
    }
    if locked || app.is_focused_scope_locked() {
        return Err(ReviewError::Locked);
    }
    if !supports(target) {
        return Err(ReviewError::InvalidTarget);
    }
    // Approved package defaults are enabled. Refuse disabled input rather than
    // silently changing it or bypassing the ordinary genuine Preview gate.
    if !effect.enabled || effect.validate_for_source(&target.source).is_err() {
        return Err(ReviewError::InvalidEffect);
    }
    if !available(app, clip) {
        return Err(ReviewError::Busy);
    }
    let stamp = Stamp::capture(app, clip);
    if !stamp.current(app) {
        return Err(ReviewError::InvalidTarget);
    }
    let handle = ReviewHandle(Arc::new(()));
    app.custom_color.draft = Some(Draft {
        stamp,
        origin: Some(handle.clone()),
        effect: Some(effect),
        preview: None,
        request: None,
        audio_status: None,
        cursor: None,
        error: None,
    });
    Ok(handle)
}

#[cfg(test)]
fn is_review_current(app: &EditorApp, handle: &ReviewHandle) -> bool {
    app.custom_color.draft.as_ref().is_some_and(|draft| {
        draft
            .origin
            .as_ref()
            .is_some_and(|origin| Arc::ptr_eq(&origin.0, &handle.0))
            && draft.stamp.current(app)
    })
}

/// Retire even an obsolete owned draft, but never a replacement or manual draft.
/// No stamp/current check is appropriate for this identity-only revocation.
pub(crate) fn revoke_if_owned(app: &mut EditorApp, handle: &ReviewHandle) -> bool {
    let owned = app
        .custom_color
        .draft
        .as_ref()
        .and_then(|draft| draft.origin.as_ref())
        .is_some_and(|origin| Arc::ptr_eq(&origin.0, &handle.0));
    if owned {
        app.custom_color.draft = None;
    }
    owned
}

#[cfg(all(test, windows))]
#[path = "automation_review/tests.rs"]
mod tests;
