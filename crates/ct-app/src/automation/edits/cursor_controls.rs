//! Three existing cursor scalars, qualified only by current saved project metadata.
use super::super::protocol::{valid_cursor_scale, valid_cursor_smoothing};
use ct_model::{ClipId, ClipSource, EditError, Project, cursor_effects::CursorEffects};
use std::collections::HashSet;
fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "cursor controls require one declared recorded screen cursor and finite saved scalars"
            .into(),
    )
}
pub(super) fn target(
    project: &mut Project,
    id: ClipId,
) -> ct_model::EditResult<&mut CursorEffects> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matching = project
        .timeline
        .tracks
        .iter()
        .enumerate()
        .flat_map(|(track, row)| {
            row.clips
                .iter()
                .enumerate()
                .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
        });
    let at = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(unsupported());
    }
    let row = &project.timeline.tracks[at.0];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &row.clips[at.1];
    let ClipSource::Media {
        media,
        video_stream: Some(video),
        ..
    } = clip.source
    else {
        return Err(unsupported());
    };
    let mut found = project.media.iter().filter(|item| item.id == media);
    let item = found.next().ok_or(EditError::NotFound)?;
    if media.0 == 0 || found.next().is_some() {
        return Err(unsupported());
    }
    let mut indices = HashSet::new();
    for stream in &item.info.video {
        if !indices.insert(stream.index)
            || stream.width == 0
            || stream.height == 0
            || stream
                .frame_rate
                .is_some_and(|rate| rate.num == 0 || rate.den == 0)
        {
            return Err(unsupported());
        }
    }
    for stream in &item.info.audio {
        if !indices.insert(stream.index) {
            return Err(unsupported());
        }
    }
    item.info.video_stream(video).ok_or_else(unsupported)?;
    // Exact existing UI screen/primary-video declaration rule, no path discovery,
    // canonicalization, existence checks, parsing or source/data permission.
    if project
        .cursor_path(clip)
        .is_none_or(|path| path.as_os_str().is_empty())
        || !clip.cursor.scale.is_finite()
        || !clip.cursor.smoothing.is_finite()
    {
        return Err(unsupported());
    }
    Ok(&mut project.timeline.tracks[at.0].clips[at.1].cursor)
}
pub(super) fn hidden(
    project: &mut Project,
    id: ClipId,
    hidden: bool,
) -> ct_model::EditResult<bool> {
    let saved = target(project, id)?;
    let changed = saved.hidden != hidden;
    if changed {
        saved.hidden = hidden;
    }
    Ok(changed)
}
pub(super) fn scale(project: &mut Project, id: ClipId, ppm: u64) -> ct_model::EditResult<bool> {
    if !valid_cursor_scale(ppm) {
        return Err(EditError::InvalidTime);
    }
    let saved = target(project, id)?;
    let value = ppm as f32 / 1_000_000.0;
    let changed = saved.scale != value;
    if changed {
        saved.scale = value;
    }
    Ok(changed)
}
pub(super) fn smoothing(project: &mut Project, id: ClipId, ppm: u64) -> ct_model::EditResult<bool> {
    if !valid_cursor_smoothing(ppm) {
        return Err(EditError::InvalidTime);
    }
    let saved = target(project, id)?;
    let value = ppm as f32 / 1_000_000.0;
    let changed = saved.smoothing != value;
    if changed {
        saved.smoothing = value;
    }
    Ok(changed)
}
pub(super) fn same_controls(before: &Project, after: &Project) -> bool {
    before.timeline.tracks.len() == after.timeline.tracks.len()
        && before
            .timeline
            .tracks
            .iter()
            .zip(&after.timeline.tracks)
            .all(|(a, b)| {
                a.id == b.id
                    && a.clips.len() == b.clips.len()
                    && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                        a.id == b.id
                            && a.cursor.hidden == b.cursor.hidden
                            && a.cursor.scale.to_bits() == b.cursor.scale.to_bits()
                            && a.cursor.smoothing.to_bits() == b.cursor.smoothing.to_bits()
                    })
            })
}
#[cfg(test)]
#[path = "cursor_controls/tests.rs"]
mod tests;
