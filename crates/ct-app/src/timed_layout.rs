//! Timed layout recipes baked into the existing renderer's ordinary channels.
//! This module has no GUI, playback, file I/O or history side effects.

use ct_engine::composition::visual_source;
use ct_model::effects::{Mask, MaskShape, RoundedCorners};
use ct_model::timed_layout::{
    CameraShape, Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence,
};
use ct_model::{Animatable, Clip, ClipId, ClipSource, Easing, Keyframe, Project, Time};

mod geometry;
use geometry::{Geometry, geometry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    MissingVisual,
    SameClip,
    Locked,
    LayerOrder,
    NoOverlap,
    InvalidRange,
    InvalidOptions,
    ManualAnimation,
    StaleRecipe,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::MissingVisual => "Choose two ordinary video clips with valid picture streams.",
            Self::SameClip => "Screen and camera must be different clips.",
            Self::Locked => "Unlock both clip tracks before changing their layout.",
            Self::LayerOrder => "Place the camera on a track above the screen, or swap their roles.",
            Self::NoOverlap => "The selected clips have no common visible interval.",
            Self::InvalidRange => "Layout boundaries and transitions must fit inside both clips.",
            Self::InvalidOptions => "The layout area, crop or offset is invalid.",
            Self::ManualAnimation => "Manual animation, rotation or another geometry owner conflicts with this layout.",
            Self::StaleRecipe => "The saved layout no longer matches the clip. Detach it to keep editing the keys manually.",
        })
    }
}
impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub screen: ClipId,
    pub camera: ClipId,
    /// Owning-composition clock, independent of either source speed.
    pub begin: Time,
    pub sequence: Sequence,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub project: Project,
}

fn add(a: Time, b: Time) -> Result<Time, Error> {
    i64::try_from(i128::from(a.ticks()) + i128::from(b.ticks()))
        .map(Time)
        .map_err(|_| Error::InvalidRange)
}

fn subtract(a: Time, b: Time) -> Result<Time, Error> {
    i64::try_from(i128::from(a.ticks()) - i128::from(b.ticks()))
        .map(Time)
        .map_err(|_| Error::InvalidRange)
}

fn clip_end(clip: &Clip) -> Result<Time, Error> {
    if clip.start < Time::ZERO || clip.duration <= Time::ZERO {
        return Err(Error::InvalidRange);
    }
    add(clip.start, clip.duration)
}

fn picture(project: &Project, id: ClipId) -> Result<(&Clip, [u32; 2], usize), Error> {
    let at = project.timeline.find(id).ok_or(Error::MissingVisual)?;
    let track = &project.timeline.tracks[at.track];
    if track.locked {
        return Err(Error::Locked);
    }
    let clip = &track.clips[at.index];
    let ClipSource::Media {
        media,
        video_stream: Some(stream),
        ..
    } = clip.source
    else {
        return Err(Error::MissingVisual);
    };
    let info = &project.media(media).ok_or(Error::MissingVisual)?.info;
    if clip.speed.is_still()
        || info
            .video
            .iter()
            .filter(|video| video.index == stream)
            .count()
            != 1
        || info.audio.iter().any(|audio| audio.index == stream)
    {
        return Err(Error::MissingVisual);
    }
    let natural = visual_source(project, clip).ok_or(Error::MissingVisual)?.0;
    if natural.contains(&0) {
        return Err(Error::MissingVisual);
    }
    clip_end(clip)?;
    Ok((clip, natural, at.track))
}

fn pair(project: &Project, screen: ClipId, camera: ClipId) -> Result<Time, Error> {
    if screen == camera {
        return Err(Error::SameClip);
    }
    let (screen, _, screen_track) = picture(project, screen)?;
    let (camera, _, camera_track) = picture(project, camera)?;
    if camera_track <= screen_track {
        return Err(Error::LayerOrder);
    }
    let start = screen.start.max(camera.start);
    if start >= clip_end(screen)?.min(clip_end(camera)?) {
        return Err(Error::NoOverlap);
    }
    Ok(start)
}

/// Starts from the shared interval, keeping the user's current crop and shape.
pub fn new_request(project: &Project, screen: ClipId, camera: ClipId) -> Result<Request, Error> {
    let begin = pair(project, screen, camera)?;
    if let Some(saved) = reopen(project, screen, camera)? {
        return Ok(saved);
    }
    let (screen_clip, _, _) = picture(project, screen)?;
    let (camera_clip, _, _) = picture(project, camera)?;
    fresh_channels(screen_clip)?;
    fresh_channels(camera_clip)?;
    let end = clip_end(screen_clip)?.min(clip_end(camera_clip)?);
    Ok(Request {
        screen,
        camera,
        begin,
        sequence: Sequence {
            duration: subtract(end, begin)?,
            segments: vec![Segment {
                start: Time::ZERO,
                preset: Preset::PictureInPicture,
                transition: Time::ZERO,
                easing: Easing::EaseInOut,
            }],
            options: Options {
                screen_crop: screen_clip.transform.crop.value,
                camera_crop: camera_clip.transform.crop.value,
                ..Options::default()
            },
        },
    })
}

fn motion_free(clip: &Clip) -> bool {
    clip.transform.rotation.keyframes.is_empty()
        && clip.transform.rotation.value == 0.0
        && clip.transform.zoom_rest.is_none()
        && clip.transform.behaviors.is_empty()
        && clip.transform.motion_path.is_none()
        && clip.transform.corner_pin.is_none()
        && clip.transitions.is_empty()
}

fn fresh_channels(clip: &Clip) -> Result<Channels, Error> {
    if !motion_free(clip)
        || !clip.transform.position.keyframes.is_empty()
        || !clip.transform.scale.keyframes.is_empty()
        || !clip.transform.opacity.keyframes.is_empty()
        || !clip.transform.crop.keyframes.is_empty()
    {
        return Err(Error::ManualAnimation);
    }
    Ok(Channels::capture(clip))
}

fn owned_recipe(
    clip: &Clip,
    canvas: [u32; 2],
    natural: [u32; 2],
    role: Role,
) -> Result<&Recipe, Error> {
    let saved = clip.timed_layout.as_ref().ok_or(Error::StaleRecipe)?;
    if saved.role != role || !motion_free(clip) || !saved.matches(clip, canvas, natural) {
        return Err(Error::StaleRecipe);
    }
    let expected = bake(
        canvas,
        natural,
        role,
        clip.duration,
        saved.local_start,
        &saved.sequence,
        &saved.baseline,
    )?;
    if expected != saved.expected {
        return Err(Error::StaleRecipe);
    }
    Ok(saved)
}

/// Reopens matching recipes only. Generic trims/splits/manual edits may leave
/// stale metadata; it is never authority to overwrite the altered channels.
pub fn reopen(project: &Project, screen: ClipId, camera: ClipId) -> Result<Option<Request>, Error> {
    pair(project, screen, camera)?;
    let (screen_clip, screen_size, _) = picture(project, screen)?;
    let (camera_clip, camera_size, _) = picture(project, camera)?;
    if screen_clip.timed_layout.is_none() && camera_clip.timed_layout.is_none() {
        return Ok(None);
    }
    let canvas = project.settings.canvas;
    let first = owned_recipe(screen_clip, canvas, screen_size, Role::Screen)?;
    let second = owned_recipe(camera_clip, canvas, camera_size, Role::Camera)?;
    let begin = add(screen_clip.start, first.local_start)?;
    if first.sequence != second.sequence || begin != add(camera_clip.start, second.local_start)? {
        return Err(Error::StaleRecipe);
    }
    Ok(Some(Request {
        screen,
        camera,
        begin,
        sequence: first.sequence.clone(),
    }))
}

/// Pure candidate generation. The controller re-runs this against fresh live
/// focused data inside its one normal edit transaction before publication.
pub fn prepare(project: &Project, request: &Request) -> Result<Prepared, Error> {
    pair(project, request.screen, request.camera)?;
    request
        .sequence
        .validate()
        .map_err(|_| Error::InvalidRange)?;
    request
        .sequence
        .options
        .validate()
        .map_err(|_| Error::InvalidOptions)?;
    let end = add(request.begin, request.sequence.duration)?;
    let canvas = project.settings.canvas;
    let mut candidate = project.clone();
    for (id, role) in [
        (request.screen, Role::Screen),
        (request.camera, Role::Camera),
    ] {
        let (clip, natural, _) = picture(project, id)?;
        if request.begin < clip.start || end > clip_end(clip)? {
            return Err(Error::InvalidRange);
        }
        let baseline = if clip.timed_layout.is_some() {
            owned_recipe(clip, canvas, natural, role)?.baseline.clone()
        } else {
            fresh_channels(clip)?
        };
        let local_start = subtract(request.begin, clip.start)?;
        let channels = bake(
            canvas,
            natural,
            role,
            clip.duration,
            local_start,
            &request.sequence,
            &baseline,
        )?;
        let recipe = Recipe {
            role,
            sequence: request.sequence.clone(),
            local_start,
            baseline,
            expected: channels.clone(),
            guard: Guard::capture(clip, canvas, natural).ok_or(Error::ManualAnimation)?,
        };
        recipe.validate().map_err(|_| Error::InvalidOptions)?;
        let at = candidate.timeline.find(id).ok_or(Error::MissingVisual)?;
        let target = &mut candidate.timeline.tracks[at.track].clips[at.index];
        channels.write_to(target);
        target.timed_layout = Some(recipe);
    }
    Ok(Prepared { project: candidate })
}

/// Publishes only the freshly generated owned channels and recipe metadata.
pub fn apply(project: &mut Project, request: &Request) -> Result<bool, Error> {
    let prepared = prepare(project, request)?;
    let mut changed = false;
    for id in [request.screen, request.camera] {
        let source = prepared
            .project
            .timeline
            .clip(id)
            .ok_or(Error::MissingVisual)?;
        let at = project.timeline.find(id).ok_or(Error::MissingVisual)?;
        let target = &mut project.timeline.tracks[at.track].clips[at.index];
        let channels = Channels::capture(source);
        changed |=
            Channels::capture(target) != channels || target.timed_layout != source.timed_layout;
        channels.write_to(target);
        target.timed_layout = source.timed_layout.clone();
    }
    Ok(changed)
}

/// Explicitly relinquishes recipe ownership, including stale recipes. The baked
/// keys and whole-clip shape stay exactly as they currently appear.
pub fn detach(project: &mut Project, screen: ClipId, camera: ClipId) -> Result<bool, Error> {
    if screen == camera {
        return Err(Error::SameClip);
    }
    for id in [screen, camera] {
        let at = project.timeline.find(id).ok_or(Error::MissingVisual)?;
        if project.timeline.tracks[at.track].locked {
            return Err(Error::Locked);
        }
    }
    let mut changed = false;
    for id in [screen, camera] {
        let at = project.timeline.find(id).ok_or(Error::MissingVisual)?;
        changed |= project.timeline.tracks[at.track].clips[at.index]
            .timed_layout
            .take()
            .is_some();
    }
    Ok(changed)
}

fn key<T: Copy>(channel: &mut Animatable<T>, time: Time, value: T, easing: Easing) {
    if let Some(last) = channel.keyframes.last_mut()
        && last.time == time
    {
        *last = Keyframe {
            time,
            value,
            easing,
        };
    } else {
        channel.keyframes.push(Keyframe {
            time,
            value,
            easing,
        });
    }
}

fn push(channels: &mut Channels, time: Time, geometry: Geometry, easing: Easing) {
    key(&mut channels.position, time, geometry.position, easing);
    key(&mut channels.scale, time, geometry.scale, easing);
    key(&mut channels.opacity, time, geometry.opacity, easing);
    key(&mut channels.crop, time, geometry.crop, easing);
}

fn base_geometry(channels: &Channels) -> Geometry {
    Geometry {
        position: channels.position.value,
        scale: channels.scale.value,
        opacity: channels.opacity.value,
        crop: channels.crop.value,
    }
}

fn bake(
    canvas: [u32; 2],
    natural: [u32; 2],
    role: Role,
    clip_duration: Time,
    local_start: Time,
    sequence: &Sequence,
    baseline: &Channels,
) -> Result<Channels, Error> {
    if !baseline.position.keyframes.is_empty()
        || !baseline.scale.keyframes.is_empty()
        || !baseline.opacity.keyframes.is_empty()
        || !baseline.crop.keyframes.is_empty()
    {
        return Err(Error::StaleRecipe);
    }
    sequence.validate().map_err(|_| Error::InvalidRange)?;
    let end = add(local_start, sequence.duration)?;
    if local_start < Time::ZERO || end > clip_duration {
        return Err(Error::InvalidRange);
    }
    let mut result = baseline.clone();
    let original = base_geometry(baseline);
    push(&mut result, Time::ZERO, original, Easing::Hold);
    let mut previous = geometry(
        canvas,
        natural,
        role,
        sequence.segments[0].preset,
        &sequence.options,
    )?;
    previous.opacity *= baseline.opacity.value;
    push(&mut result, local_start, previous, Easing::Hold);
    for (index, segment) in sequence.segments.iter().enumerate().skip(1) {
        let begin = add(local_start, segment.start)?;
        let following = sequence
            .segments
            .get(index + 1)
            .map_or(sequence.duration, |next| next.start);
        let available = subtract(following, segment.start)?;
        // Keep a distinct endpoint before a later cut or restoration. One-tick
        // segments are exact cuts; no duplicate-time keys or unchecked sums.
        let duration = Time(segment.transition.ticks().min(available.ticks() - 1));
        let mut current = geometry(canvas, natural, role, segment.preset, &sequence.options)?;
        current.opacity *= baseline.opacity.value;
        if duration > Time::ZERO {
            push(&mut result, begin, previous, segment.easing);
            push(&mut result, add(begin, duration)?, current, Easing::Hold);
        } else {
            push(&mut result, begin, current, Easing::Hold);
        }
        previous = current;
    }
    if end < clip_duration {
        push(&mut result, end, original, Easing::Hold);
    }
    if role == Role::Camera {
        match sequence.options.camera_shape {
            CameraShape::Preserve => {}
            CameraShape::Rectangle => {
                result.mask = None;
                result.corners = None;
            }
            CameraShape::Rounded => {
                result.mask = None;
                result.corners = Some(RoundedCorners::default());
            }
            CameraShape::Circle => {
                let [left, top, right, bottom] = geometry::camera_crop(natural, &sequence.options)?;
                result.mask = Some(Mask {
                    shape: MaskShape::Ellipse,
                    rect: [left, top, 1.0 - left - right, 1.0 - top - bottom],
                    radius: 0.0,
                    feather: 0.0,
                    invert: false,
                });
                result.corners = None;
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
