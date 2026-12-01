//! Existing ordinary Line end markers only, matching the local UI's freehand guard.
use super::super::protocol::AnnotationLineEnd;
use ct_model::{
    ClipId, ClipSource, EditError, Timeline,
    annotation::{AnnotationKind, LineEnd},
};

fn to_model(value: AnnotationLineEnd) -> LineEnd {
    match value {
        AnnotationLineEnd::None => LineEnd::None,
        AnnotationLineEnd::Arrow => LineEnd::Arrow,
        AnnotationLineEnd::Dot => LineEnd::Dot,
    }
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    start: AnnotationLineEnd,
    end: AnnotationLineEnd,
) -> ct_model::EditResult<()> {
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation annotation identity is ambiguous".into(),
        ));
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let ClipSource::Annotation(annotation) = &mut row.clips[index].source else {
        return Err(unsupported());
    };
    if annotation.freehand.is_some() {
        return Err(unsupported());
    }
    let AnnotationKind::Line {
        start: saved_start,
        end: saved_end,
    } = &mut annotation.kind
    else {
        return Err(unsupported());
    };
    let start = to_model(start);
    let end = to_model(end);
    if *saved_start != start {
        *saved_start = start;
    }
    if *saved_end != end {
        *saved_end = end;
    }
    Ok(())
}
fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "line ends require an existing Line annotation without freehand geometry".into(),
    )
}

#[cfg(test)]
#[path = "annotation_line_ends/tests.rs"]
mod tests;
