//! Existing matte slot only: one local track reference or explicit slot removal.
use super::super::protocol::{ClipMatteMode, Edit, EditResult};
use ct_model::{
    ClipId, EditError, Timeline, TrackId,
    matte::{Matte, MatteSource},
};

fn invalid() -> EditError {
    EditError::UnsupportedGroup(
        "track matte requires a unique focused picture and another unique local source track"
            .into(),
    )
}
fn target(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matches = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(invalid());
    }
    let row = &timeline.tracks[at.0];
    if row.locked {
        return Err(EditError::Locked);
    }
    if !row.clips[at.1].source.has_video() {
        return Err(invalid());
    }
    Ok(at)
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    source: TrackId,
    mode: ClipMatteMode,
) -> ct_model::EditResult<()> {
    if source.0 == 0 {
        return Err(EditError::InvalidTime);
    }
    let at = target(timeline, id)?;
    let mut matches = timeline
        .tracks
        .iter()
        .enumerate()
        .filter_map(|(index, track)| (track.id == source).then_some(index));
    let source_row = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() || source_row == at.0 {
        return Err(invalid());
    }
    // Source visibility/lock/content are read-only and never become readiness
    // admission. Actual layout recipes and existing renderer graph policy stay.
    let value = Some(Matte {
        source: MatteSource::Track(source),
        mode: mode.into(),
    });
    let saved = &mut timeline.tracks[at.0].clips[at.1].effects.matte;
    if *saved != value {
        *saved = value;
    }
    Ok(())
}
pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let at = target(timeline, id)?;
    // Explicit recovery clears either Track or Media, including dangling IDs,
    // without resolving sources/media/files or changing the containing track.
    timeline.tracks[at.0].clips[at.1].effects.matte = None;
    Ok(())
}
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    Ok(match edit {
        Edit::SetClipTrackMatte {
            clip,
            matte_track,
            matte_mode,
        } => {
            set(
                timeline,
                ClipId(clip.0),
                TrackId(matte_track.0),
                *matte_mode,
            )?;
            EditResult::SetClipTrackMatte { clip: *clip }
        }
        Edit::ClearClipMatte { clip } => {
            clear(timeline, ClipId(clip.0))?;
            EditResult::ClearClipMatte { clip: *clip }
        }
        _ => unreachable!("matte edit"),
    })
}
pub(super) fn same(a: &Timeline, b: &Timeline) -> bool {
    a.tracks.len() == b.tracks.len()
        && a.tracks.iter().zip(&b.tracks).all(|(a, b)| {
            a.id == b.id
                && a.clips.len() == b.clips.len()
                && a.clips
                    .iter()
                    .zip(&b.clips)
                    .all(|(a, b)| a.id == b.id && a.effects.matte == b.effects.matte)
        })
}

#[cfg(test)]
#[path = "clip_matte/tests.rs"]
mod tests;
