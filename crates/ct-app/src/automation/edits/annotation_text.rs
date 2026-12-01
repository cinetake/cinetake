//! Literal existing shape text only; never create a text block or alter its style.
use super::super::protocol::MAX_TEXT_BYTES;
use ct_model::{ClipId, ClipSource, EditError, Timeline, annotation::AnnotationKind};

pub(super) fn update(timeline: &mut Timeline, id: ClipId, text: &str) -> ct_model::EditResult<()> {
    if text.len() > MAX_TEXT_BYTES || text.contains('\0') {
        return Err(EditError::InvalidTime);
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
            "annotation identity is ambiguous".into(),
        ));
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let ClipSource::Annotation(annotation) = &mut row.clips[index].source else {
        return Err(unsupported());
    };
    if !matches!(annotation.kind, AnnotationKind::Shape(_)) {
        return Err(unsupported());
    }
    let block = annotation.text.as_mut().ok_or_else(unsupported)?;
    if block.text != text {
        block.text = text.to_owned();
    }
    Ok(())
}
fn unsupported() -> EditError {
    EditError::UnsupportedGroup("text update requires an existing shape text block".into())
}

#[cfg(test)]
#[path = "annotation_text/tests.rs"]
mod tests;
