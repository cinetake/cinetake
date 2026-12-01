//! Existing built-in/Original cursor choices, qualified by saved metadata only.
use super::super::protocol::{CursorBuiltinShape, Edit, EditResult};
use ct_model::{
    ClipId, ClipSource, EditError, Project, cursor_edit::CursorReplacement,
    cursor_effects::CursorEffects,
};
use std::collections::HashSet;

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "cursor replacement requires one declared recorded screen cursor".into(),
    )
}
pub(super) fn locate(project: &Project, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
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
    if project
        .cursor_path(clip)
        .is_none_or(|path| path.as_os_str().is_empty())
    {
        return Err(unsupported());
    }
    // Source qualification matches the established declaration rule. Unrelated
    // scalars and an old custom path/hotspot are neither read nor validated.
    Ok(at)
}
pub(super) fn target(
    project: &mut Project,
    id: ClipId,
) -> ct_model::EditResult<&mut CursorEffects> {
    let at = locate(project, id)?;
    Ok(&mut project.timeline.tracks[at.0].clips[at.1].cursor)
}
pub(super) fn set(
    project: &mut Project,
    id: ClipId,
    shape: CursorBuiltinShape,
) -> ct_model::EditResult<()> {
    target(project, id)?.replacement = Some(CursorReplacement::BuiltIn(shape.into()));
    Ok(())
}
pub(super) fn clear(project: &mut Project, id: ClipId) -> ct_model::EditResult<()> {
    target(project, id)?.replacement = None;
    Ok(())
}
pub(super) fn apply(project: &mut Project, edit: &Edit) -> ct_model::EditResult<EditResult> {
    Ok(match edit {
        Edit::SetClipCursorBuiltin { clip, cursor_shape } => {
            set(project, ClipId(clip.0), *cursor_shape)?;
            EditResult::SetClipCursorBuiltin { clip: *clip }
        }
        Edit::ClearClipCursorReplacement { clip } => {
            clear(project, ClipId(clip.0))?;
            EditResult::ClearClipCursorReplacement { clip: *clip }
        }
        _ => unreachable!("cursor replacement edit"),
    })
}
fn same_slot(a: Option<&CursorReplacement>, b: Option<&CursorReplacement>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(CursorReplacement::BuiltIn(a)), Some(CursorReplacement::BuiltIn(b))) => a == b,
        (
            Some(CursorReplacement::Custom {
                path: a,
                hotspot: x,
            }),
            Some(CursorReplacement::Custom {
                path: b,
                hotspot: y,
            }),
        ) => a == b && x.iter().zip(y).all(|(a, b)| a.to_bits() == b.to_bits()),
        _ => false,
    }
}
pub(super) fn same(a: &Project, b: &Project) -> bool {
    a.timeline.tracks.len() == b.timeline.tracks.len()
        && a.timeline
            .tracks
            .iter()
            .zip(&b.timeline.tracks)
            .all(|(a, b)| {
                a.id == b.id
                    && a.clips.len() == b.clips.len()
                    && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                        a.id == b.id
                            && same_slot(
                                a.cursor.replacement.as_ref(),
                                b.cursor.replacement.as_ref(),
                            )
                    })
            })
}

#[cfg(test)]
#[path = "cursor_builtin/tests.rs"]
mod tests;
