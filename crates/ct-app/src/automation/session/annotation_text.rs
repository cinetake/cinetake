//! Raw stored shape text, bounded per page without font lookup or content changes.
use super::{ClipAnnotationText, bounded_text};
use ct_model::{Clip, ClipSource};
pub(super) fn inspect(clip: &Clip) -> ClipAnnotationText {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return ClipAnnotationText::None {};
    };
    let Some(text) = annotation.text.as_ref() else {
        return ClipAnnotationText::None {};
    };
    let (text, text_truncated) = bounded_text(&text.text);
    ClipAnnotationText::Stored {
        text,
        text_truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Annotation, Time};
    #[test]
    fn annotation_text_raw_read_bounds_utf8_without_changing_saved_text() {
        let long = "界".repeat(2000);
        let clip = Clip::new(
            Time::ZERO,
            Time::from_millis(1000),
            ClipSource::Annotation(Box::new(Annotation::text(long.clone()))),
            Time::ZERO,
            None,
        );
        let before = clip.clone();
        let ClipAnnotationText::Stored {
            text,
            text_truncated,
        } = inspect(&clip)
        else {
            panic!()
        };
        assert!(text_truncated);
        assert!(text.len() <= super::super::MAX_INSPECT_TEXT_BYTES);
        assert!(long.starts_with(&text));
        assert_eq!(clip, before);
    }
}
