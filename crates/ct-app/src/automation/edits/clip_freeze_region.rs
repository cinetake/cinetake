//! Existing source-time frozen region; all source probing stays outside an edit.
use super::super::protocol::{ClipMaskShape, valid_clip_freeze_region};
use ct_model::{
    Clip, ClipId, ClipSource, EditError, MediaKind, Project, Time,
    effects::{FreezeRegion, MaskShape},
};

#[derive(Clone, Copy)]
pub(super) struct Parameters {
    pub(super) shape: ClipMaskShape,
    pub(super) left_ppm: u64,
    pub(super) top_ppm: u64,
    pub(super) width_ppm: u64,
    pub(super) height_ppm: u64,
    pub(super) radius_millipixels: u64,
    pub(super) feather_millipixels: u64,
    pub(super) frame: i64,
}

fn target(project: &Project, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    let mut matches = project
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
    let at = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(unsupported());
    }
    let track = &project.timeline.tracks[at.0];
    if track.locked {
        return Err(EditError::Locked);
    }
    let clip = &track.clips[at.1];
    if !clip.can_be_still()
        || !matches!(
            clip.source,
            ClipSource::Media {
                video_stream: Some(_),
                ..
            }
        )
    {
        return Err(unsupported());
    }
    Ok(at)
}
fn unsupported() -> EditError {
    EditError::UnsupportedGroup("freeze region requires an existing timed video source".into())
}
fn source_end(project: &Project, clip: &Clip) -> ct_model::EditResult<Time> {
    let ClipSource::Media {
        media,
        video_stream: Some(index),
        ..
    } = &clip.source
    else {
        return Err(unsupported());
    };
    let mut items = project.media.iter().filter(|item| item.id == *media);
    let item = items.next().ok_or_else(unsupported)?;
    if items.next().is_some() || item.info.kind() != Some(MediaKind::Video) {
        return Err(unsupported());
    }
    let mut streams = item
        .info
        .video
        .iter()
        .filter(|stream| stream.index == *index);
    let stream = streams.next().ok_or_else(unsupported)?;
    if streams.next().is_some()
        || stream.width == 0
        || stream.height == 0
        || item.info.audio.iter().any(|s| s.index == *index)
    {
        return Err(unsupported());
    }
    let end = clip
        .source_len
        .ok_or_else(unsupported)?
        .min(item.info.duration);
    if end <= Time::ZERO {
        return Err(unsupported());
    }
    Ok(end)
}
pub(super) fn set(
    project: &mut Project,
    id: ClipId,
    value: Parameters,
) -> ct_model::EditResult<()> {
    if !valid_clip_freeze_region(
        value.left_ppm,
        value.top_ppm,
        value.width_ppm,
        value.height_ppm,
        value.radius_millipixels,
        value.feather_millipixels,
        value.frame,
    ) {
        return Err(EditError::InvalidTime);
    }
    let (track, index) = target(project, id)?;
    let clip = &project.timeline.tracks[track].clips[index];
    if Time(value.frame) >= source_end(project, clip)? {
        return Err(EditError::SourceTooShort);
    }
    let region = FreezeRegion {
        shape: match value.shape {
            ClipMaskShape::Rectangle => MaskShape::Rectangle,
            ClipMaskShape::Ellipse => MaskShape::Ellipse,
        },
        rect: [
            value.left_ppm as f32 / 1_000_000.0,
            value.top_ppm as f32 / 1_000_000.0,
            value.width_ppm as f32 / 1_000_000.0,
            value.height_ppm as f32 / 1_000_000.0,
        ],
        radius: value.radius_millipixels as f32 / 1000.0,
        feather: value.feather_millipixels as f32 / 1000.0,
        frame: Time(value.frame),
    };
    let saved = &mut project.timeline.tracks[track].clips[index].effects.freeze;
    if *saved != Some(region) {
        *saved = Some(region);
    }
    Ok(())
}
pub(super) fn clear(project: &mut Project, id: ClipId) -> ct_model::EditResult<()> {
    // Remove malformed old values without probing or rewriting other source metadata.
    let (track, index) = target(project, id)?;
    let _ = project.timeline.tracks[track].clips[index]
        .effects
        .freeze
        .take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_freeze_region/tests.rs"]
mod tests;
