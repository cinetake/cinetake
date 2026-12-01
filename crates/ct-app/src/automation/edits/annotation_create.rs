//! Explicit ordinary annotation creation on one existing nonmagnetic root track.
use super::super::protocol::{
    AnnotationCreateKind, AnnotationCreateShape, AnnotationCreateVisualizer, AnnotationRegionKind,
    MAX_TEXT_BYTES, valid_annotation_create_interval,
};
use ct_model::{
    Annotation, Clip, ClipId, ClipSource, EditError, Project, Time, TrackId,
    annotation::{EffectKind, ShapeKind},
};

fn annotation(kind: &AnnotationCreateKind) -> ct_model::EditResult<Annotation> {
    Ok(match kind {
        AnnotationCreateKind::Text { text } => {
            if text.len() > MAX_TEXT_BYTES || text.contains('\0') {
                return Err(EditError::InvalidTime);
            }
            Annotation::text(text)
        }
        AnnotationCreateKind::Shape { shape } => Annotation::shape(
            match shape {
                AnnotationCreateShape::Rectangle => ShapeKind::Rectangle,
                AnnotationCreateShape::RoundedRectangle => ShapeKind::RoundedRectangle,
                AnnotationCreateShape::Ellipse => ShapeKind::Ellipse,
                AnnotationCreateShape::Triangle => ShapeKind::Triangle,
                AnnotationCreateShape::SpeechBubble => ShapeKind::SpeechBubble,
            },
            [255; 4],
        ),
        AnnotationCreateKind::Line {} => Annotation::arrow([255; 4]),
        AnnotationCreateKind::Visualizer { visualizer } => match visualizer {
            AnnotationCreateVisualizer::Levels => Annotation::audio_level_bars(),
            AnnotationCreateVisualizer::Waveform => Annotation::audio_waveform(),
            AnnotationCreateVisualizer::Spectrum => Annotation::audio_spectrum(),
        },
        AnnotationCreateKind::Region { effect } => Annotation::effect(match effect {
            AnnotationRegionKind::Blur => EffectKind::Blur,
            AnnotationRegionKind::Pixelate => EffectKind::Pixelate,
            AnnotationRegionKind::Highlight => EffectKind::Highlight,
            AnnotationRegionKind::Spotlight => EffectKind::Spotlight,
        }),
    })
}
pub(super) fn insert(
    project: &mut Project,
    track: TrackId,
    start: i64,
    duration: i64,
    kind: &AnnotationCreateKind,
) -> ct_model::EditResult<ClipId> {
    if !valid_annotation_create_interval(start, duration) {
        return Err(EditError::InvalidTime);
    }
    let mut found = project
        .timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, row)| row.id == track);
    let (index, row) = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation track identity is ambiguous".into(),
        ));
    }
    if row.locked {
        return Err(EditError::Locked);
    }
    if row.magnetic {
        return Err(EditError::UnsupportedGroup(
            "annotation creation requires a nonmagnetic track".into(),
        ));
    }
    // Ordinary insertion's normalization/caption hooks use existing clip clocks.
    project
        .timeline
        .validate()
        .map_err(|_| EditError::InvalidTime)?;
    let mut annotation = annotation(kind)?;
    project.theme_annotation(&mut annotation);
    let incoming = Clip::new(
        Time(start),
        Time(duration),
        ClipSource::Annotation(Box::new(annotation)),
        Time::ZERO,
        None,
    );
    let mut next = project.timeline.clone();
    let id = next.insert_clip(index, incoming.clone())?;
    let mut expected = project.timeline.tracks.clone();
    let mut inserted = incoming;
    inserted.id = id;
    expected[index].clips.push(inserted);
    expected[index].clips.sort_by_key(|clip| clip.start);
    // Permit only the ordinary allocator state and one exact new clip, never
    // incidental follower/transition/caption/group normalization or repacking.
    if next.tracks != expected
        || next.markers != project.timeline.markers
        || next.captions != project.timeline.captions
        || next.camera != project.timeline.camera
    {
        return Err(EditError::UnsupportedGroup(
            "ordinary annotation insertion would change existing content".into(),
        ));
    }
    next.validate().map_err(|_| EditError::InvalidTime)?;
    project.timeline = next;
    Ok(id)
}

#[cfg(test)]
#[path = "annotation_create/tests.rs"]
mod tests;
