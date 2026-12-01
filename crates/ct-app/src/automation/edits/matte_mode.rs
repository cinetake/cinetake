//! Existing saved matte mode only, independent of source choice or authority.
use super::super::protocol::{ClipMatteMode, Edit, EditResult};
use ct_model::{ClipId, EditError, Timeline};

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    mode: ClipMatteMode,
) -> ct_model::EditResult<()> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matches = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation clip identity is ambiguous".into(),
        ));
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut row.clips[index];
    if !clip.source.has_video() {
        return Err(EditError::UnsupportedGroup(
            "matte mode requires a focused picture".into(),
        ));
    }
    let matte = clip.effects.matte.as_mut().ok_or(EditError::NotFound)?;
    // The UI's mode combo is independent of source choice. Preserve even zero,
    // dangling or expired-authority Track/Media IDs without any lookup or I/O.
    matte.mode = mode.into();
    Ok(())
}

pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    let Edit::SetClipMatteMode { clip, matte_mode } = edit else {
        unreachable!("matte mode edit")
    };
    set(timeline, ClipId(clip.0), *matte_mode)?;
    Ok(EditResult::SetClipMatteMode { clip: *clip })
}

// Complete saved matte slots contain only Eq enums/IDs. Root folds this narrow
// family with SetTrack/Clear when integrating their pending shared comparator.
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
#[path = "matte_mode/tests.rs"]
mod tests;
