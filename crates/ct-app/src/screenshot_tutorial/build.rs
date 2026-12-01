//! Builds ordinary editable timeline content. The caller owns transaction rollback.
use std::collections::HashMap;
use std::path::Path;

use ct_model::annotation::{AnnotationKind, EffectKind, ShapeKind, Stroke};
use ct_model::timeline::MIN_CLIP_DURATION;
use ct_model::transition::{Transition, TransitionKind};
use ct_model::{Animatable, Annotation, Clip, ClipId, ClipSource, Edge, MediaItem, Project, Time};

use super::Step;
use crate::app::EditorApp;

const MIN_STEP: Time = Time::from_millis(100);
const MAX_STEP: Time = Time::from_millis(60_000);
const MAX_DISSOLVE: Time = Time::from_millis(2_000);
const CLICK_LENGTH: Time = Time::from_millis(600);

/// Total duration, with every eventual absolute clock checked before publication.
pub(super) fn validate(steps: &[Step], start: Time) -> Result<Time, String> {
    if steps.is_empty() || steps.len() > 32 {
        return Err("A screenshot tutorial needs 1..32 steps".into());
    }
    if start < Time::ZERO {
        return Err("Screenshot tutorial start must be nonnegative".into());
    }
    let mut total = Time::ZERO;
    let mut sources = HashMap::new();
    for step in steps {
        if !(MIN_STEP..=MAX_STEP).contains(&step.duration) {
            return Err("Screenshot step duration must be 0.1..60 seconds".into());
        }
        if !(Time::ZERO..=MAX_DISSOLVE).contains(&step.dissolve) {
            return Err("Screenshot dissolve must be 0..2 seconds".into());
        }
        if step.label.chars().count() > 200 {
            return Err("Screenshot labels are limited to 200 characters".into());
        }
        let source = &step.source;
        if source.path.as_os_str().is_empty()
            || !source.info.is_still_image
            || source.info.video.len() != 1
            || !source.info.audio.is_empty()
            || source.info.video[0].width == 0
            || source.info.video[0].height == 0
        {
            return Err(
                "Each tutorial source must be one analyzed still image without audio".into(),
            );
        }
        let metadata = (&source.info, source.mirror_horizontal);
        if let Some(previous) = sources.insert(source.path.as_path(), metadata)
            && previous != metadata
        {
            return Err("Repeated screenshot paths have conflicting source metadata".into());
        }
        if let Some([x, y, w, h]) = step.focus
            && (![x, y, w, h].into_iter().all(unit)
                || w <= 0.0
                || h <= 0.0
                || x + w > 1.0
                || y + h > 1.0)
        {
            return Err("Screenshot focus must be a positive rectangle inside the image".into());
        }
        if let Some(click) = &step.click {
            if !click.point.into_iter().all(unit)
                || click.at < Time::ZERO
                || click.at >= step.duration
            {
                return Err("Screenshot click must be inside the image and its step time".into());
            }
            // Preserve the authored start and step end; never silently widen or shift.
            if step.duration.0 - click.at.0 < MIN_CLIP_DURATION.0 {
                return Err("Screenshot click needs at least 1 ms before the step ends".into());
            }
        }
        total = checked_add(total, step.duration)?;
        checked_add(start, total)?;
    }
    Ok(total)
}

fn unit(value: f32) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

fn checked_add(a: Time, b: Time) -> Result<Time, String> {
    a.0.checked_add(b.0)
        .map(Time)
        .ok_or_else(|| "Screenshot tutorial time exceeds the timeline clock".into())
}

/// Call only inside one editor transaction or on an isolated disposable preview.
/// Existing content is untouched; fresh image/annotation tracks are appended above it.
pub(super) fn insert(
    project: &mut Project,
    steps: &[Step],
    start: Time,
) -> Result<Vec<ClipId>, String> {
    validate(steps, start)?;
    let canvas = project.settings.canvas;
    if canvas.contains(&0) {
        return Err("Screenshot tutorial needs a positive composition canvas".into());
    }
    let image_track = add_track(project);
    let focus_track = steps
        .iter()
        .any(|s| s.focus.is_some())
        .then(|| add_track(project));
    let click_track = steps
        .iter()
        .any(|s| s.click.is_some())
        .then(|| add_track(project));
    let label_track = steps
        .iter()
        .any(|s| !s.label.trim().is_empty())
        .then(|| add_track(project));
    let mut media: HashMap<&Path, MediaItem> = HashMap::new();
    let mut result = Vec::new();
    let mut image_ids = Vec::with_capacity(steps.len());
    let mut at = start;
    for step in steps {
        let item = if let Some(item) = media.get(step.source.path.as_path()) {
            item.clone()
        } else {
            let item = MediaItem {
                id: project.new_media_id(),
                path: step.source.path.clone(),
                name: step.source.name.clone(),
                info: step.source.info.clone(),
                cursor: None,
                provenance: None,
            };
            project.media.push(item.clone());
            media.insert(step.source.path.as_path(), item.clone());
            item
        };
        let mut clip = EditorApp::clip_for_media(&item, at);
        clip.duration = step.duration;
        if step.source.mirror_horizontal {
            // Corner pins use the fitted display rectangle. Reflect after the
            // media rotation, including the quarter-turns for EXIF 5 and 7.
            clip.transform.corner_pin = Some(ct_model::motion::CornerPin {
                points: [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(Animatable::constant),
            });
        }
        let id = project
            .timeline
            .insert_clip(image_track, clip)
            .map_err(|e| e.to_string())?;
        image_ids.push(id);
        result.push(id);

        let fitted = ct_engine::composition::fitted_size(item.info.video[0].display_size(), canvas);
        if let (Some([x, y, w, h]), Some(track)) = (step.focus, focus_track) {
            let mut annotation = Annotation::effect(EffectKind::Spotlight);
            annotation.size = [w * fitted[0], h * fitted[1]];
            if let AnnotationKind::Effect(effect) = &mut annotation.kind {
                effect.ellipse = false;
                effect.amount = 0.6;
                effect.feather = (fitted[0].min(fitted[1]) * 0.015).min(24.0);
            }
            let position = image_position([x + w / 2.0, y + h / 2.0], fitted);
            result.push(add_annotation(
                project,
                track,
                annotation,
                position,
                at,
                step.duration,
            )?);
        }
        if let (Some(click), Some(track)) = (&step.click, click_track) {
            let mut annotation = Annotation::shape(ShapeKind::Ellipse, [255, 64, 64, 255]);
            let diameter = (fitted[0].min(fitted[1]) * 0.08).clamp(1.0, 64.0);
            annotation.size = [diameter; 2];
            annotation.style.fill = None;
            annotation.style.stroke = Some(Stroke {
                color: [255, 64, 64, 255],
                width: (diameter * 0.075).clamp(1.0, 6.0),
                dashed: false,
            });
            let click_start = checked_add(at, click.at)?;
            let length = CLICK_LENGTH.min(Time(step.duration.0 - click.at.0));
            result.push(add_annotation(
                project,
                track,
                annotation,
                image_position(click.point, fitted),
                click_start,
                length,
            )?);
        }
        if let Some(track) = label_track
            && !step.label.trim().is_empty()
        {
            let height = canvas[1] as f32;
            let mut annotation = Annotation::text(step.label.clone());
            annotation.size = [canvas[0] as f32 * 0.9, height * 0.18];
            annotation.style.fill = Some([16, 18, 24, 220]);
            if let Some(text) = &mut annotation.text {
                text.size = (height * 0.042).clamp(1.0, 64.0);
                text.padding = (height * 0.012).min(24.0);
                text.color = [255; 4];
            }
            result.push(add_annotation(
                project,
                track,
                annotation,
                [0.0, height * 0.37],
                at,
                step.duration,
            )?);
        }
        at = checked_add(at, step.duration)?;
    }
    // Native fitting accounts for both neighbours and already-used transition room.
    // The final outgoing setting is intentionally ignored; no fade to empty is added.
    for (index, step) in steps.iter().take(steps.len() - 1).enumerate() {
        if step.dissolve > Time::ZERO {
            project
                .timeline
                .set_transition(
                    image_ids[index],
                    Edge::End,
                    Some(Transition {
                        kind: TransitionKind::Fade,
                        duration: step.dissolve,
                        easing: None,
                    }),
                )
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(result)
}

fn add_track(project: &mut Project) -> usize {
    let index = project.timeline.tracks.len();
    project.timeline.add_track(index);
    project.timeline.tracks[index].magnetic = false;
    index
}

/// Image coordinates are relative to the fitted, centered display rectangle.
/// Transform.position is a canvas-pixel offset from the canvas centre, not 0..1.
fn image_position(point: [f32; 2], fitted: [f32; 2]) -> [f32; 2] {
    [(point[0] - 0.5) * fitted[0], (point[1] - 0.5) * fitted[1]]
}

fn add_annotation(
    project: &mut Project,
    track: usize,
    annotation: Annotation,
    position: [f32; 2],
    start: Time,
    duration: Time,
) -> Result<ClipId, String> {
    checked_add(start, duration)?;
    let mut clip = Clip::new(
        start,
        duration,
        ClipSource::Annotation(Box::new(annotation)),
        Time::ZERO,
        None,
    );
    clip.transform.position = Animatable::constant(position);
    project
        .timeline
        .insert_clip(track, clip)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_points_follow_portrait_fit_and_small_images_are_not_enlarged() {
        let portrait = ct_engine::composition::fitted_size([400, 800], [1920, 1080]);
        assert_eq!(portrait, [400.0, 800.0]);
        assert_eq!(image_position([0.0, 0.25], portrait), [-200.0, -200.0]);
        let landscape = ct_engine::composition::fitted_size([3840, 2160], [1920, 1080]);
        assert_eq!(image_position([1.0, 1.0], landscape), [960.0, 540.0]);
    }

    #[test]
    fn terminal_clock_is_checked_without_saturating_or_wrapping() {
        assert_eq!(
            checked_add(Time(i64::MAX - 1), Time(1)).unwrap(),
            Time(i64::MAX)
        );
        assert!(checked_add(Time(i64::MAX), Time(1)).is_err());
    }
}
