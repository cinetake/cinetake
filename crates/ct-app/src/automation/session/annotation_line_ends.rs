//! Raw saved Line markers plus freehand presence; this is not edit eligibility.
use super::{AnnotationLineEnd, AnnotationLineEnds};
use ct_model::{
    Clip, ClipSource,
    annotation::{AnnotationKind, LineEnd},
};

fn from_model(value: LineEnd) -> AnnotationLineEnd {
    match value {
        LineEnd::None => AnnotationLineEnd::None,
        LineEnd::Arrow => AnnotationLineEnd::Arrow,
        LineEnd::Dot => AnnotationLineEnd::Dot,
    }
}
pub(super) fn inspect(clip: &Clip) -> AnnotationLineEnds {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return AnnotationLineEnds::None {};
    };
    let AnnotationKind::Line { start, end } = annotation.kind else {
        return AnnotationLineEnds::None {};
    };
    AnnotationLineEnds::Stored {
        start: from_model(start),
        end: from_model(end),
        freehand: annotation.freehand.is_some(),
    }
}

#[cfg(test)]
#[path = "annotation_line_ends/tests.rs"]
mod tests;
