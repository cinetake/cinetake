//! Turns a project at a point in time into a [`Scene`] for the compositor.
//!
//! Pure functions: the frame lookup is passed in, so geometry can be tested without
//! decoders or a GPU.

use ct_model::annotation::{AnnotationKind, EffectKind as ModelEffect};
#[cfg(test)]
use ct_model::transition::TransitionKind;
use ct_model::transition::{Role, TransitionEffect};
use ct_model::{Clip, ClipId, ClipSource, MediaKind, Project, Speed, Time, Track};
use ct_render::{
    Affine2, Effect, EffectKind, ImageData, Layer, LayerContent, Scene, SpotlightStyle,
};

use crate::scene_cache::{RING_SIZE, SceneCache};
use std::collections::HashMap;

/// Where a visual clip is drawn at a given time.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub clip: ClipId,
    pub track: usize,
    /// Visible (cropped) rectangle on the canvas.
    pub transform: Affine2,
    /// Full (uncropped) rectangle on the canvas; used for selection handles.
    pub full_transform: Affine2,
    /// Size factor of the full rectangle: the clip's scale times the transition's.
    pub scale: f32,
    /// Hidden part of the clip (left, top, right, bottom) as fractions in display
    /// orientation: the clip's crop plus transition wipes.
    pub crop: [f32; 4],
    /// Sampled clip crop before a transition further hides the picture.
    pub own_crop: [f32; 4],
    pub opacity: f32,
    pub uv: [f32; 4],
    /// Rotation of the decoded picture relative to its display orientation (degrees).
    pub media_rotation: i32,
    /// Mix towards a color (from fade-through transitions): RGB and amount.
    pub fade: [f32; 4],
}

/// Size of `source` scaled down to fit into `canvas` (never scaled up).
pub fn fitted_size(source: [u32; 2], canvas: [u32; 2]) -> [f32; 2] {
    let (w, h) = (source[0].max(1) as f32, source[1].max(1) as f32);
    let scale = (canvas[0] as f32 / w).min(canvas[1] as f32 / h).min(1.0);
    [w * scale, h * scale]
}

/// Display size of a clip's picture and the media rotation, if the clip is visual.
pub fn visual_source(project: &Project, clip: &Clip) -> Option<([u32; 2], i32)> {
    match &clip.source {
        ClipSource::Color(_) | ClipSource::Background(_) => Some((project.settings.canvas, 0)),
        ClipSource::Group(group) => Some((group.canvas.unwrap_or(project.settings.canvas), 0)),
        ClipSource::Annotation(a) => Some((a.size.map(|v| v.max(1.0).round() as u32), 0)),
        ClipSource::Svg(artwork) => Some((artwork.viewport, 0)),
        ClipSource::Lottie(artwork) => Some((artwork.viewport, 0)),
        ClipSource::Media {
            media,
            video_stream,
            ..
        } => {
            let item = project.media(*media)?;
            let video = item.info.video_stream((*video_stream)?)?;
            Some((video.display_size(), video.rotation))
        }
    }
}

/// Time range in which clip `index` of `track` is drawn: its own range, extended
/// around cuts that carry a transition between clips.
pub fn visible_span(track: &Track, index: usize) -> (Time, Time) {
    let clip = &track.clips[index];
    let lead = index
        .checked_sub(1)
        .and_then(|i| track.transition_between(i))
        .map_or(Time::ZERO, |t| t.duration / 2);
    let tail = track
        .transition_between(index)
        .map_or(Time::ZERO, |t| t.duration - t.duration / 2);
    (clip.start - lead, clip.end() + tail)
}

/// Visual clips at time `t`, bottom-up (hidden tracks excluded). During a transition
/// between two clips both are listed, in drawing order.
pub fn visible_clips(project: &Project, t: Time) -> Vec<(usize, &Clip)> {
    visible_on(&project.timeline, t)
}

pub(crate) fn visible_on(timeline: &ct_model::Timeline, t: Time) -> Vec<(usize, &Clip)> {
    let mut visible = Vec::new();
    for (index, track) in timeline.tracks.iter().enumerate() {
        if track.hidden {
            continue;
        }
        let first = visible.len();
        for (i, clip) in track.clips.iter().enumerate() {
            if !clip.source.has_video() {
                continue;
            }
            let (start, end) = visible_span(track, i);
            if start <= t && t < end {
                visible.push((index, clip));
            }
        }
        // Growing and folding departures draw over the incoming picture.
        if visible.len() - first == 2 {
            let outgoing = visible[first].1;
            if outgoing
                .transitions
                .end
                .is_some_and(|tr| tr.kind.outgoing_on_top())
            {
                visible.swap(first, first + 1);
            }
        }
    }
    visible
}

/// How transitions change `clip` (on `track`) at timeline time `t`.
pub fn transition_effect(track: &Track, clip: &Clip, t: Time) -> TransitionEffect {
    let Some(index) = track.clips.iter().position(|c| c.id == clip.id) else {
        return TransitionEffect::default();
    };
    let progress = |from: Time, duration: Time| {
        ((t - from).as_seconds() / duration.as_seconds().max(1e-6)) as f32
    };
    let before = index
        .checked_sub(1)
        .and_then(|i| track.transition_between(i));
    let after = track.transition_between(index);
    // Between clips: centred on the cut.
    if let Some(tr) = before {
        let from = clip.start - tr.duration / 2;
        if t >= from && t < from + tr.duration {
            return tr.effect(Role::Incoming, progress(from, tr.duration), true);
        }
    }
    if let Some(tr) = after {
        let from = clip.end() - tr.duration / 2;
        if t >= from && t < from + tr.duration {
            return tr.effect(Role::Outgoing, progress(from, tr.duration), true);
        }
    }
    // Single edges.
    if before.is_none()
        && let Some(tr) = clip.transitions.start
        && t < clip.start + tr.duration
    {
        return tr.effect(Role::Incoming, progress(clip.start, tr.duration), false);
    }
    if after.is_none()
        && let Some(tr) = clip.transitions.end
        && t >= clip.end() - tr.duration
    {
        let from = clip.end() - tr.duration;
        return tr.effect(Role::Outgoing, progress(from, tr.duration), false);
    }
    TransitionEffect::default()
}

/// Size of a clip at scale 1 in canvas pixels: media fitted into the canvas,
/// annotations at their own size.
pub fn base_size(project: &Project, clip: &Clip) -> Option<[f32; 2]> {
    match &clip.source {
        ClipSource::Annotation(a) => Some(a.size),
        _ => visual_source(project, clip)
            .map(|(display, _)| fitted_size(display, project.settings.canvas)),
    }
}

/// Placement of `clip` (on `track`) at timeline time `t`.
pub fn placement(project: &Project, clip: &Clip, track: usize, t: Time) -> Option<Placement> {
    placement_picture(project, clip, track, t, false)
}

/// Neutral own geometry keeps a singular center scale from destroying the picture.
/// Crop, opacity and transition values are still evaluated only at center time.
fn placement_picture(
    project: &Project,
    clip: &Clip,
    track: usize,
    t: Time,
    neutral: bool,
) -> Option<Placement> {
    let (_, media_rotation) = visual_source(project, clip)?;
    let fitted = base_size(project, clip)?;
    let canvas = project.settings.canvas;
    let local = t - clip.start;
    let tr = &clip.transform;
    let fx = project
        .timeline
        .tracks
        .get(track)
        .map_or_else(TransitionEffect::default, |tk| {
            transition_effect(tk, clip, t)
        });
    let evaluated = tr.evaluated(local);
    let scale = if neutral {
        1.0
    } else {
        evaluated.scale.max(0.0)
    } * fx.scale;
    let rotation = if neutral { 0.0 } else { evaluated.rotation };
    let position = if neutral {
        [0.0; 2]
    } else {
        evaluated.position
    };
    let mut opacity = evaluated.opacity.clamp(0.0, 1.0) * fx.opacity;

    let full = [fitted[0] * scale, fitted[1] * scale];
    let center = [
        canvas[0] as f32 / 2.0 + position[0] + fx.offset[0] * canvas[0] as f32,
        canvas[1] as f32 / 2.0 + position[1] + fx.offset[1] * canvas[1] as f32,
    ];
    let full_transform = Affine2::rect(center, full, rotation);

    // Crop in display orientation: shrink the rectangle and move its centre.
    // Annotations are resized instead of cropped.
    let crop = if matches!(clip.source, ClipSource::Annotation(_)) {
        [0.0; 4]
    } else {
        evaluated.crop
    };
    let own_crop = crop.map(|c| c.clamp(0.0, 0.95));
    let [mut l, mut top, mut r, mut b] = own_crop;
    // Wipes crop the visible part further.
    let (w_left, h_left) = (1.0 - l - r, 1.0 - top - b);
    l += fx.crop[0] * w_left;
    r += fx.crop[2] * w_left;
    top += fx.crop[1] * h_left;
    b += fx.crop[3] * h_left;
    if 1.0 - l - r < 1e-3 || 1.0 - top - b < 1e-3 {
        opacity = 0.0;
    }
    let visible = [
        full[0] * (1.0 - l - r).max(1e-3),
        full[1] * (1.0 - top - b).max(1e-3),
    ];
    let offset = [full[0] * (l - r) / 2.0, full[1] * (top - b) / 2.0];
    let (sin, cos) = rotation.to_radians().sin_cos();
    let visible_center = [
        center[0] + offset[0] * cos - offset[1] * sin,
        center[1] + offset[0] * sin + offset[1] * cos,
    ];
    // The decoded picture may be stored rotated (phone videos): draw it with the extra
    // rotation and swapped extents so that it appears upright.
    let (rect_size, uv, extra) = match media_rotation.rem_euclid(360) {
        90 => ([visible[1], visible[0]], [top, r, 1.0 - b, 1.0 - l], 90.0),
        180 => (visible, [r, b, 1.0 - l, 1.0 - top], 180.0),
        270 => ([visible[1], visible[0]], [b, l, 1.0 - top, 1.0 - r], 270.0),
        _ => (visible, [l, top, 1.0 - r, 1.0 - b], 0.0),
    };
    let transform = Affine2::rect(visible_center, rect_size, rotation + extra);
    Some(Placement {
        clip: clip.id,
        track,
        transform,
        full_transform,
        scale,
        crop: [l, top, r, b],
        own_crop,
        opacity,
        uv,
        media_rotation,
        fade: fx.fade,
    })
}

/// Placements of every visible clip at `t`, bottom-up.
pub fn placements(project: &Project, t: Time) -> Vec<Placement> {
    visible_clips(project, t)
        .into_iter()
        .filter_map(|(track, clip)| placement(project, clip, track, t))
        .collect()
}

/// The whole device around the clip placed at `pl`, when it is shown in a device frame
/// (see [`crate::device_frames::device_rect`]): selecting it on the canvas and its
/// handles take that rectangle.
pub fn frame_rect(project: &Project, pl: &Placement) -> Option<Affine2> {
    let clip = project.timeline.clip(pl.clip)?;
    let frame = crate::device_frames::drawn_frame(clip)?;
    crate::device_frames::device_rect(clip, frame, pl)
}

/// Topmost clip whose visible area (or device, see [`frame_rect`]) contains canvas
/// point `p`.
pub fn hit_test(project: &Project, t: Time, p: [f32; 2]) -> Option<ClipId> {
    placements(project, t)
        .into_iter()
        .rev()
        .find(|pl| {
            let p = crate::camera::for_track(project, pl.track, t).invert(p);
            let Some(clip) = project.timeline.clip(pl.clip) else {
                return false;
            };
            let p = if let Some(transition) =
                transition_effect(&project.timeline.tracks[pl.track], clip, t).picture
            {
                let Some(point) =
                    crate::transitions::source_point(transition, project.settings.canvas, p)
                else {
                    return false;
                };
                point
            } else {
                p
            };
            let p = project
                .timeline
                .clip(pl.clip)
                .and_then(|clip| clip.transform.corner_pin.as_ref().map(|pin| (clip, pin)))
                .and_then(|(clip, pin)| corner_warp(pl.full_transform, pin.at(t - clip.start)))
                .and_then(|warp| warp.inverse())
                .and_then(|inverse| inverse.apply(p))
                .unwrap_or(p);
            frame_rect(project, pl)
                .unwrap_or(pl.transform)
                .invert(p)
                .is_some_and(|[u, v]| (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v))
        })
        .map(|pl| pl.clip)
}

/// The scene at time `t`. `frame` supplies the current picture of media clips, with
/// premultiplied alpha ([`ct_media::VideoDecoder::set_premultiplied`]); clips whose
/// frame is not decoded yet are skipped. Annotations are drawn with `pixel_scale`
/// target pixels per canvas pixel (so text stays sharp when the output is larger
/// than the canvas).
pub fn build_scene(
    project: &Project,
    t: Time,
    pixel_scale: f32,
    cache: &mut SceneCache,
    frame: impl FnMut(ClipId) -> Option<ImageData>,
) -> Scene {
    build_scene_with_options(
        project,
        t,
        pixel_scale,
        cache,
        frame,
        SceneOptions::default(),
    )
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SceneOptions<'a> {
    /// Overview only: nested timelines retain their own cameras.
    pub bypass_current_camera: bool,
    /// Canonical stereo peaks at the enclosing render's time, shared by nested
    /// visuals. None means unknown; Some([0, 0]) represents known silence.
    pub audio_levels: Option<[f32; 2]>,
    /// A coherent signed history at the same outer time; nested source clocks do
    /// not shift it. Borrowed once for this scene traversal, never serialized.
    pub audio_waveform: Option<&'a ct_draw::WaveformWindow>,
    /// Canonical display heights at the same enclosing composition time.
    pub audio_spectrum: Option<&'a ct_draw::SpectrumDisplay>,
    /// Validated per-annotation source dispatch; supersedes legacy global signals.
    pub audio_frame: Option<&'a crate::audio_levels::AudioFrame<'a>>,
    /// Masks of clips that remove their background. None draws such clips without a
    /// mask and records nothing (thumbnails and other side previews).
    pub background_masks: Option<&'a crate::background_masks::BackgroundMasks>,
}

#[derive(Clone, Copy)]
struct SceneScope<'a> {
    path: &'a [ClipId],
    options: SceneOptions<'a>,
    camera_rasters: bool,
    outer_time: Time,
    audio_owner: bool,
}

pub fn build_scene_with_options(
    project: &Project,
    t: Time,
    pixel_scale: f32,
    cache: &mut SceneCache,
    mut frame: impl FnMut(ClipId) -> Option<ImageData>,
    options: SceneOptions<'_>,
) -> Scene {
    let scopes = crate::nested::Scopes::new(project);
    let camera_rasters = crate::camera::has_camera(&project.timeline);
    let mut scene = build_scene_inner(
        project,
        t,
        pixel_scale,
        cache,
        &mut frame,
        &scopes,
        SceneScope {
            path: &[],
            options,
            camera_rasters,
            outer_time: t,
            audio_owner: options
                .audio_frame
                .is_none_or(|audio| audio.matches(project)),
        },
    );
    if camera_rasters {
        crate::camera::prepare_rasters(&mut scene);
    } else {
        crate::motion_blur::prepare(&mut scene);
    }
    scene
}

fn build_scene_inner(
    project: &Project,
    t: Time,
    pixel_scale: f32,
    cache: &mut SceneCache,
    frame: &mut dyn FnMut(ClipId) -> Option<ImageData>,
    scopes: &crate::nested::Scopes,
    scope: SceneScope<'_>,
) -> Scene {
    let SceneScope {
        path,
        options,
        camera_rasters,
        ..
    } = scope;
    cache.begin_scene();
    let bg = project.settings.background;
    let mut groups = Vec::new();
    let mut deferred = HashMap::new();
    let mut active_groups = Vec::new();
    for (track, clip) in crate::mattes::required_clips(project, t) {
        let camera = if options.bypass_current_camera {
            crate::camera::CameraMap::IDENTITY
        } else {
            crate::camera::for_track(project, track, t)
        };
        if clip.effects.motion_blur.is_some_and(|blur| {
            blur.validate().is_err() || !ct_model::effects::MotionBlur::supports(&clip.source)
        }) {
            // Direct scene callers may supply unvalidated projects. Never render an
            // unsupported saved effect as a silently different unblurred picture.
            continue;
        }
        let content = clip
            .effects
            .motion_blur
            .is_some_and(|blur| blur.include_content);
        if content {
            match crate::motion_blur::content_sampling(
                project,
                clip,
                track,
                t,
                camera,
                !options.bypass_current_camera,
            ) {
                Ok(Some(content)) => {
                    let raster_scale = pixel_scale * camera.scale;
                    let runtime_id = scopes.clip(path, clip.id);
                    let mut samples: Vec<Vec<Layer>> = Vec::with_capacity(content.times.len());
                    for (index, sample) in content.times.iter().enumerate() {
                        // Clamped boundary samples repeat a time; reuse that picture.
                        let layers = match index.checked_sub(1) {
                            Some(previous) if content.times[previous] == *sample => {
                                samples[previous].clone()
                            }
                            _ => clip_layers(
                                project,
                                clip,
                                track,
                                *sample,
                                false,
                                ClipScales {
                                    raster: raster_scale,
                                    sampled: content.max_scale,
                                },
                                cache,
                                frame,
                                scopes,
                                scope,
                                &mut active_groups,
                                None,
                            )
                            .unwrap_or_default(),
                        };
                        samples.push(layers);
                    }
                    if samples.iter().all(Vec::is_empty) {
                        continue; // Invisible throughout the exposure.
                    }
                    match content.picture(samples, raster_scale, cache.max_texture_dimension()) {
                        Some(layer) => groups.push((track, clip.id, vec![layer])),
                        // Never substitute a sharp picture for a refused exposure.
                        None => cache.record_sample_error(
                            crate::scene_cache::MotionBlurSampleError {
                                clip: runtime_id,
                                reason:
                                    crate::scene_cache::MotionBlurSampleFailure::InvalidTransform,
                            }
                            .into(),
                        ),
                    }
                    continue;
                }
                // Static, zero or inactive exposure keeps the ordinary picture.
                Ok(None) => {}
                Err(reason) => {
                    cache.record_sample_error(
                        crate::scene_cache::MotionBlurSampleError {
                            clip: scopes.clip(path, clip.id),
                            reason,
                        }
                        .into(),
                    );
                    continue;
                }
            }
        }
        let sampling = match (!content)
            .then(|| {
                crate::motion_blur::sampling(
                    project,
                    clip,
                    track,
                    t,
                    camera,
                    !options.bypass_current_camera,
                )
            })
            .transpose()
            .map(Option::flatten)
        {
            Ok(sampling) => sampling,
            Err(reason) => {
                cache.record_sample_error(
                    crate::scene_cache::MotionBlurSampleError {
                        clip: scopes.clip(path, clip.id),
                        reason,
                    }
                    .into(),
                );
                continue;
            }
        };
        let raster_scale = pixel_scale * camera.scale;
        let sampled_scale = sampling.as_ref().map_or(1.0, |samples| samples.max_scale);
        let neutral = sampling
            .as_ref()
            .is_some_and(|samples| !samples.defer_picture);
        let runtime_id = scopes.clip(path, clip.id);
        let Some(mut clip_layers) = clip_layers(
            project,
            clip,
            track,
            t,
            neutral,
            ClipScales {
                raster: raster_scale,
                sampled: sampled_scale,
            },
            cache,
            frame,
            scopes,
            scope,
            &mut active_groups,
            sampling.as_ref(),
        ) else {
            continue;
        };
        if let Some(sampling) = sampling {
            if sampling.defer_picture {
                deferred.insert(
                    clip.id,
                    crate::motion_blur::DeferredExposure {
                        sampling,
                        raster_scale,
                        texture_limit: cache.max_texture_dimension(),
                    },
                );
            } else {
                let Some(layer) =
                    sampling.picture(clip_layers, raster_scale, cache.max_texture_dimension())
                else {
                    if sampling.camera_motion {
                        cache.record_sample_error(
                            crate::scene_cache::MotionBlurSampleError {
                                clip: runtime_id,
                                reason:
                                    crate::scene_cache::MotionBlurSampleFailure::InvalidTransform,
                            }
                            .into(),
                        );
                    }
                    continue;
                };
                clip_layers = vec![layer];
            }
        }
        groups.push((track, clip.id, clip_layers));
    }
    cache.groups.retain(|id, _| active_groups.contains(id));
    let assembly = crate::mattes::assemble_with_exposure(
        project,
        t,
        &groups,
        &mut cache.matte_media,
        options.bypass_current_camera,
        camera_rasters.then_some(pixel_scale),
        &deferred,
    );
    for (clip, reason) in assembly.errors {
        cache.record_sample_error(
            crate::scene_cache::MotionBlurSampleError {
                clip: scopes.clip(path, clip),
                reason,
            }
            .into(),
        );
    }
    let mut layers = assembly.layers;
    let caption_camera =
        if !options.bypass_current_camera && project.timeline.captions.camera_follow {
            crate::camera::for_timeline(project, t)
        } else {
            crate::camera::CameraMap::IDENTITY
        };
    let mut captions = crate::captions::layers_scoped(
        project,
        t,
        pixel_scale * caption_camera.scale,
        &mut cache.annotations,
        |id| scopes.caption(path, id),
    );
    caption_camera.map_layers(&mut captions);
    layers.extend(captions);
    layers.extend(crate::watermark::watermark_layer(
        project,
        pixel_scale,
        &mut cache.watermark,
    ));
    cache.annotations.end_frame();
    cache.svg_rasters.end_frame();
    cache.device_frames.end_frame();
    Scene {
        size: project.settings.canvas,
        background: bg.map(|v| v as f32 / 255.0),
        layers,
    }
}

/// Scale factors for one clip picture: target pixels per canvas pixel including the
/// center camera, and the greatest transform-exposure sample magnification.
#[derive(Clone, Copy)]
struct ClipScales {
    raster: f32,
    sampled: f32,
}

/// Every layer of one clip at owner time `t`, in canvas space, including its device
/// frame, cursor and corner pin. `neutral` draws the own pose at identity for a
/// transform exposure; `styles` adjusts the layers before the corner pin.
#[allow(clippy::too_many_arguments)]
fn clip_layers(
    project: &Project,
    clip: &Clip,
    track: usize,
    t: Time,
    neutral: bool,
    scales: ClipScales,
    cache: &mut SceneCache,
    frame: &mut dyn FnMut(ClipId) -> Option<ImageData>,
    scopes: &crate::nested::Scopes,
    scope: SceneScope<'_>,
    active_groups: &mut Vec<ClipId>,
    styles: Option<&crate::motion_blur::Sampling>,
) -> Option<Vec<Layer>> {
    let SceneScope {
        path,
        options,
        camera_rasters,
        outer_time,
        audio_owner,
    } = scope;
    let raster_scale = scales.raster;
    let sampled_scale = scales.sampled;
    let content_scale = raster_scale * sampled_scale;
    let runtime_id = scopes.clip(path, clip.id);
    let pl = placement_picture(project, clip, track, t, neutral)?;
    if pl.opacity <= 0.0 {
        return None;
    }
    let mut transform = pl.transform;
    let content = match &clip.source {
        ClipSource::Group(group) => {
            let child = crate::nested::child_project(project, group);
            let mut child_path = path.to_vec();
            child_path.push(clip.id);
            active_groups.push(runtime_id);
            let texture_limit = cache.max_texture_dimension();
            let child_cache = cache.groups.entry(runtime_id).or_default();
            child_cache.set_max_texture_dimension(texture_limit);
            let canvas = child.settings.canvas;
            let displayed =
                pl.full_transform.a.hypot(pl.full_transform.b) / canvas[0].max(1) as f32;
            let scene = build_scene_inner(
                &child,
                source_time(project, clip, t),
                content_scale * displayed,
                child_cache,
                frame,
                scopes,
                SceneScope {
                    path: &child_path,
                    options: SceneOptions {
                        bypass_current_camera: false,
                        ..options
                    },
                    ..scope
                },
            );
            if let Some(error) = child_cache.sample_error() {
                cache.record_sample_error(error);
            }
            // Rasterize the subcomposition at its displayed scale, so enlarging
            // a group does not first flatten sharp text into a smaller texture.
            let allocation_scale =
                (displayed * sampled_scale).min(4096.0 / canvas[0].max(canvas[1]).max(1) as f32);
            let size = canvas.map(|value| (value as f32 * allocation_scale).ceil().max(1.0) as u32);
            let scene = if !camera_rasters && size != scene.size {
                scale_scene(scene, size)
            } else {
                scene
            };
            LayerContent::Composition(Box::new(scene))
        }
        ClipSource::Color(c) => LayerContent::Solid(c.map(|v| v as f32 / 255.0)),
        ClipSource::Background(bg) => {
            LayerContent::Procedural(crate::backgrounds::procedural(bg, clip.source_time(t)))
        }
        ClipSource::Media { .. } => LayerContent::PremultipliedImage(frame(runtime_id)?),
        ClipSource::Svg(artwork) => {
            let display_scale =
                pl.full_transform.a.hypot(pl.full_transform.b) / artwork.viewport[0].max(1) as f32;
            let texture_limit = cache.max_texture_dimension();
            let image = cache.svg_rasters.image(
                runtime_id,
                artwork,
                content_scale * display_scale,
                texture_limit,
            )?;
            LayerContent::PremultipliedImage(image)
        }
        ClipSource::Lottie(artwork) => {
            let display_scale =
                pl.full_transform.a.hypot(pl.full_transform.b) / artwork.viewport[0].max(1) as f32;
            let texture_limit = cache.max_texture_dimension();
            let Some(image) = cache.svg_rasters.lottie_image(
                runtime_id,
                artwork,
                source_time(project, clip, t),
                content_scale * display_scale,
                texture_limit,
            ) else {
                if let Some(error) = cache.svg_rasters.sample_error() {
                    cache.record_lottie_sample_error(error);
                }
                return None;
            };
            LayerContent::PremultipliedImage(image)
        }
        ClipSource::Annotation(a) => match a.kind {
            AnnotationKind::Effect(effect) => {
                let fill = a.style.fill.unwrap_or([255, 236, 64, 255]);
                let kind = match effect.kind {
                    ModelEffect::Blur => EffectKind::Blur {
                        radius: effect.amount,
                    },
                    ModelEffect::Pixelate => EffectKind::Pixelate {
                        block: effect.amount,
                    },
                    ModelEffect::Highlight => EffectKind::Highlight {
                        color: [fill[0], fill[1], fill[2]].map(|v| v as f32 / 255.0),
                        strength: effect.amount,
                    },
                    // Dims the whole canvas around it.
                    ModelEffect::Spotlight => EffectKind::Spotlight { dim: effect.amount },
                };
                LayerContent::Effect(Effect {
                    kind,
                    ellipse: effect.ellipse,
                    feather: effect.feather,
                })
            }
            _ => {
                // Includes the zoom of transitions.
                let scale = pl.scale;
                let mut animated = (**a).clone();
                let reveal = clip.transform.evaluated(t - clip.start).text;
                if reveal < 1.0
                    && let Some(text) = &mut animated.text
                {
                    let count = (text.text.chars().count() as f32 * reveal.clamp(0.0, 1.0)).floor()
                        as usize;
                    text.text = text.text.chars().take(count).collect();
                }
                let signals = if a.is_audio_visualizer() {
                    if let Some(audio) = options.audio_frame {
                        let signals = audio.signal(path, clip.id, outer_time, audio_owner)?;
                        // Only the validated scene adapter can provide local signals.
                        // The saved annotation and unscoped raster guards stay intact.
                        animated.audio_source =
                            ct_model::annotation::AudioVisualizerSource::Composition;
                        Some(signals)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let (levels, waveform, spectrum) = match signals.as_ref() {
                    Some(signal) => (
                        Some(signal.levels),
                        signal.waveform.as_deref(),
                        signal.spectrum.as_deref(),
                    ),
                    None => (
                        options.audio_levels,
                        options.audio_waveform,
                        options.audio_spectrum,
                    ),
                };
                let (image, margin) = cache.annotations.image_at_with_audio_signals(
                    runtime_id,
                    &animated,
                    scale * raster_scale,
                    t - clip.start,
                    levels,
                    waveform,
                    spectrum,
                )?;
                // The image covers the box plus its margin.
                let rotation = clip.transform.rotation.at(t - clip.start);
                let center = pl.full_transform.apply(0.5, 0.5);
                let size = [
                    (a.size[0] + 2.0 * margin) * scale,
                    (a.size[1] + 2.0 * margin) * scale,
                ];
                // Wipes crop the whole image (annotations are never stored rotated,
                // so `uv` is the crop in box orientation): the quad shrinks with the
                // texture coordinates, so the drawing is cut, not stretched.
                transform = sub_rect(&Affine2::rect(center, size, rotation), pl.uv);
                LayerContent::PremultipliedImage(image)
            }
        },
    };
    // A device frame casts the clip's shadow and glow from under it and covers its
    // edge.
    let frame = crate::device_frames::drawn_frame(clip).and_then(|frame| {
        let cache = &mut cache.device_frames;
        crate::device_frames::frame_layers(
            project,
            clip,
            runtime_id,
            frame,
            &pl,
            content_scale,
            cache,
        )
    });
    let (under, over) = frame.map_or((None, None), |f| (f.under, Some(f.over)));
    let mut clip_layers: Vec<Layer> = under.into_iter().collect();
    let mut layer = Layer::new(content, transform);
    layer.opacity = pl.opacity;
    layer.uv = pl.uv;
    layer.fade = pl.fade;
    layer.style = crate::layer_style::layer_style_at(clip, &pl, cache, t);
    if let Some(masks) = options.background_masks {
        masks.apply(project, clip, runtime_id, t, &mut layer);
    }
    // The cursor spotlight goes into the clip's own style; the other cursor layers
    // are drawn over the clip.
    let mut cursor = Vec::new();
    if matches!(clip.source, ClipSource::Media { .. }) {
        cursor_layers(
            project,
            clip,
            t,
            (&pl, content_scale),
            cache,
            &mut layer,
            &mut cursor,
        );
    }
    clip_layers.push(layer);
    clip_layers.extend(cursor);
    if let Some(over) = over {
        clip_layers.push(over);
        crate::device_frames::fade_as_one(clip, pl.opacity, &mut clip_layers);
    }
    if let Some(sampling) = styles {
        sampling.center_styles(&mut clip_layers);
    }
    if let Some(pin) = &clip.transform.corner_pin
        && let Some(warp) = corner_warp(pl.full_transform, pin.at(t - clip.start))
    {
        if matches!(clip.source, ClipSource::Annotation(ref a) if matches!(a.kind,AnnotationKind::Effect(_)))
        {
            for layer in &mut clip_layers {
                layer.perspective =
                    Some(warp.then(ct_render::Projective2::affine(layer.transform)));
            }
        } else {
            clip_layers = vec![warp_layers(clip_layers, project.settings.canvas, warp)];
        }
    }
    Some(clip_layers)
}

/// Maps canvas pixels through the clip's perspective corners.
pub fn corner_warp(rect: Affine2, points: [[f32; 2]; 4]) -> Option<ct_render::Projective2> {
    let corners = points.map(|[u, v]| rect.apply(u, v));
    Some(
        ct_render::Projective2::quad(corners)?
            .then(ct_render::Projective2::affine(rect).inverse()?),
    )
}

/// Flattens all parts of a clip before pinning it, including its text, cursor and frame.
fn warp_layers(mut layers: Vec<Layer>, _canvas: [u32; 2], warp: ct_render::Projective2) -> Layer {
    let mut bounds = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for layer in &layers {
        for [x, y] in layer.transform.corners() {
            bounds[0] = bounds[0].min(x);
            bounds[1] = bounds[1].min(y);
            bounds[2] = bounds[2].max(x);
            bounds[3] = bounds[3].max(y);
        }
    }
    // Preserve the whole source, including pixels outside the canvas that the pin
    // can bring back into view, and enough margin for shadow and glow.
    let margin = layers
        .iter()
        .filter_map(|l| l.style.as_ref())
        .map(|s| {
            let shadow = s.shadow.map_or(0.0, |shadow| {
                shadow.blur + shadow.offset[0].abs().max(shadow.offset[1].abs())
            });
            shadow.max(s.glow.map_or(0.0, |glow| glow.radius))
        })
        .fold(2.0_f32, f32::max);
    bounds = [
        (bounds[0] - margin).floor(),
        (bounds[1] - margin).floor(),
        (bounds[2] + margin).ceil(),
        (bounds[3] + margin).ceil(),
    ];
    let [x0, y0, x1, y1] = bounds;
    let transform = Affine2::rect(
        [(x0 + x1) / 2.0, (y0 + y1) / 2.0],
        [(x1 - x0).max(1.0), (y1 - y0).max(1.0)],
        0.0,
    );
    for layer in &mut layers {
        layer.transform.tx -= x0;
        layer.transform.ty -= y0;
    }
    let size = [(x1 - x0).max(1.0) as u32, (y1 - y0).max(1.0) as u32];
    let mut inner = Scene {
        size,
        background: [0.0; 4],
        layers,
    };
    // A large pre-pin scale must not allocate an unbounded intermediate texture.
    let reduction = (4096.0 / size[0].max(size[1]) as f32).min(1.0);
    if reduction < 1.0 {
        inner = scale_scene(
            inner,
            size.map(|v| (v as f32 * reduction).ceil().max(1.0) as u32),
        );
    }
    let mut layer = Layer::new(LayerContent::Composition(Box::new(inner)), transform);
    layer.perspective = Some(warp.then(ct_render::Projective2::affine(transform)));
    layer
}

/// The part `[u0, v0, u1, v1]` of `t`'s unit square as a rectangle of its own.
pub(crate) fn sub_rect(t: &Affine2, [u0, v0, u1, v1]: [f32; 4]) -> Affine2 {
    let [tx, ty] = t.apply(u0, v0);
    Affine2 {
        a: t.a * (u1 - u0),
        b: t.b * (u1 - u0),
        c: t.c * (v1 - v0),
        d: t.d * (v1 - v0),
        tx,
        ty,
    }
}

/// The recorded cursor of a screen recording clip and its effects: the spotlight goes
/// into the style of the clip's own `clip_layer`, the rest into `layers` drawn over it.
fn cursor_layers(
    project: &Project,
    clip: &Clip,
    t: Time,
    (pl, pixel_scale): (&Placement, f32),
    cache: &mut SceneCache,
    clip_layer: &mut Layer,
    layers: &mut Vec<Layer>,
) {
    let Some(media) = clip.source.media_id() else {
        return;
    };
    let Some(path) = project.cursor_path(clip) else {
        return;
    };
    let Some(track) = cache.edited_cursor_track(clip.id, media, path, &clip.cursor.path) else {
        return;
    };
    let fx = &clip.cursor;
    let st = source_time(project, clip, t);
    let Some(sample) = track.smoothed_at(st, fx.smoothing) else {
        return;
    };
    let [w, h] = track.size.map(|v| v.max(1) as f32);
    let (nx, ny) = (sample.x / w, sample.y / h);
    // This is the same edited, smoothed sample and source clock as the existing
    // cursor overlays. The effect reads original recording-space coordinates;
    // crop, media/display rotation and canvas placement do not rebase them.
    // Display Hide only hides the pointer artwork, not the recorded signal.
    if let Some(cursor) = clip_layer
        .style
        .as_mut()
        .and_then(|style| style.custom_color.as_mut())
        .and_then(|color| color.cursor.as_mut())
    {
        *cursor = ct_render::custom_color::RecordedCursor::sample(
            [nx, ny],
            sample.visible && track.size.into_iter().all(|n| n > 0),
        );
    }
    // Only where the clip is visible (not cropped, wiped or masked away).
    let [l, top, r, b] = pl.crop;
    let mask = clip.effects.mask;
    let inside = |x: f32, y: f32| {
        x >= l && x <= 1.0 - r && y >= top && y <= 1.0 - b && mask.is_none_or(|m| m.contains(x, y))
    };
    let ft = pl.full_transform;
    // Canvas pixels per recorded pixel, and the clip's rotation.
    let k = (ft.a * ft.a + ft.b * ft.b).sqrt() / w;
    let rotation = ft.b.atan2(ft.a).to_degrees();
    let circle =
        |center: [f32; 2], radius: f32| Affine2::rect(center, [2.0 * radius * k; 2], rotation);
    let effect = |kind, feather: f32, transform, opacity| {
        let mut layer = Layer::new(
            LayerContent::Effect(Effect {
                kind,
                ellipse: true,
                feather: feather * k,
            }),
            transform,
        );
        layer.opacity = opacity;
        layer
    };
    // Effect layers ignore `fade`. The highlight, which tints the picture, fades out
    // while the clip fades through black or white; the magnifier shows the faded
    // picture anyway. (The spotlight, part of the clip's style, is faded with it.)
    let tint_opacity = pl.opacity * (1.0 - pl.fade[3].clamp(0.0, 1.0));
    let center = ft.apply(nx, ny);
    let shown = sample.visible && inside(nx, ny);

    if shown {
        if let Some(s) = fx.spotlight {
            // Darkens the rest of the clip's picture, not the canvas: the clip's own
            // shader does it, so what its effects cut away (rounded corners, mask,
            // chroma key) keeps showing what is below unchanged.
            let r = s.radius * k;
            let [rx, ry] = [r / ft.a.hypot(ft.b), r / ft.c.hypot(ft.d)];
            let style = clip_layer.style.get_or_insert_default();
            style.spotlight = Some(SpotlightStyle {
                rect: crate::layer_style::picture_rect(pl, [nx - rx, ny - ry, nx + rx, ny + ry]),
                feather: s.radius * 0.35 * k,
                dim: s.dim,
            });
        }
        if let Some(m) = fx.magnify {
            layers.push(effect(
                EffectKind::Magnify { zoom: m.zoom },
                2.0,
                circle(center, m.radius),
                pl.opacity,
            ));
        }
        if let Some(hl) = fx.highlight {
            layers.push(effect(
                EffectKind::Highlight {
                    color: [hl.color[0], hl.color[1], hl.color[2]].map(|v| v as f32 / 255.0),
                    strength: hl.color[3] as f32 / 255.0,
                },
                hl.radius * 0.3,
                circle(center, hl.radius),
                tint_opacity,
            ));
        }
    }
    // Nothing happens in a frozen picture: stills draw no rings.
    if let Some(rings) = fx.clicks.filter(|_| !clip.is_still()) {
        // Rings last their length on the timeline, so in media time `speed` times as
        // long.
        let duration = rings.duration * clip.speed.factor() as f32;
        for (click, p) in track.active_clicks(st, duration) {
            let (cx, cy) = (click.x / w, click.y / h);
            if !inside(cx, cy) {
                continue;
            }
            let eased = 1.0 - (1.0 - p) * (1.0 - p);
            let radius = rings.radius * (0.3 + 0.7 * eased);
            let image = match rings.style {
                ct_model::cursor_effects::ClickStyle::Rings => {
                    crate::click_visual::ring(2.0 * radius * k * pixel_scale)
                }
                ct_model::cursor_effects::ClickStyle::Target => {
                    Some(crate::click_visual::target(2.0 * radius * k * pixel_scale))
                }
            };
            let Some((image, margin)) = image else {
                continue;
            };
            // The raster includes a margin around the ring box.
            let grow = (RING_SIZE + 2.0 * margin) / RING_SIZE;
            let mut layer = Layer::new(
                LayerContent::PremultipliedImage(image),
                Affine2::rect(ft.apply(cx, cy), [2.0 * radius * k * grow; 2], rotation),
            );
            let color = rings.color(click.button);
            layer.opacity = pl.opacity * (1.0 - p) * color[3] as f32 / 255.0;
            // The ring is white: `fade` replaces its color with the ring color, mixed
            // like the clip itself when it fades through black or white.
            let [fr, fg, fb, amount] = pl.fade;
            let mix = |c: u8, to: f32| {
                let c = c as f32 / 255.0;
                c + (to - c) * amount
            };
            layer.fade = [mix(color[0], fr), mix(color[1], fg), mix(color[2], fb), 1.0];
            layers.push(layer);
        }
    }
    let replacement = fx.replacement.as_ref().and_then(|replacement| {
        cache
            .cursor_assets
            .image_at_scale(replacement, fx.scale.max(0.05) * k * pixel_scale)
            .ok()
    });
    let picture = replacement.or_else(|| {
        let image = cache.cursor_image(media, path, sample.image)?;
        let shape = track.images.get(&sample.image)?;
        Some((image, shape.hotspot.map(|v| v as f32), 1.0))
    });
    if shown
        && !fx.hidden
        && let Some((image, hotspot, raster_scale)) = picture
    {
        let s = fx.scale.max(0.05) / raster_scale;
        let (iw, ih) = (image.width as f32 * s, image.height as f32 * s);
        let left = (sample.x - hotspot[0] * s) / w;
        let top_edge = (sample.y - hotspot[1] * s) / h;
        let [tx, ty] = ft.apply(left, top_edge);
        let transform = Affine2 {
            a: ft.a * iw / w,
            b: ft.b * iw / w,
            c: ft.c * ih / h,
            d: ft.d * ih / h,
            tx,
            ty,
        };
        let mut layer = Layer::new(LayerContent::Image(image), transform);
        layer.opacity = pl.opacity;
        layer.fade = pl.fade;
        layers.push(layer);
    }
}

/// Scales a canvas-space scene to a render target of a different size.
pub fn scale_scene(mut scene: Scene, target: [u32; 2]) -> Scene {
    scale_scene_inner(&mut scene, target, true);
    crate::motion_blur::prepare(&mut scene);
    scene
}

pub(crate) fn scale_scene_geometry(scene: &mut Scene, target: [u32; 2]) {
    scale_scene_inner(scene, target, false);
}

fn scale_scene_inner(scene: &mut Scene, target: [u32; 2], rasters: bool) {
    let sx = target[0] as f32 / scene.size[0].max(1) as f32;
    let sy = target[1] as f32 / scene.size[1].max(1) as f32;
    let s = (sx + sy) / 2.0;
    let scale = |t: &mut Affine2| {
        t.a *= sx;
        t.c *= sx;
        t.tx *= sx;
        t.b *= sy;
        t.d *= sy;
        t.ty *= sy;
    };
    for layer in &mut scene.layers {
        scale(&mut layer.transform);
        if let Some(perspective) = layer.perspective {
            layer.perspective = Some(perspective.scaled(sx, sy));
        }
        layer.effect_origin[0] *= sx;
        layer.effect_origin[1] *= sy;
        if rasters && let LayerContent::Composition(nested) = &mut layer.content {
            let nested_size = [
                (nested.size[0] as f32 * sx).round().max(1.0) as u32,
                (nested.size[1] as f32 * sy).round().max(1.0) as u32,
            ];
            scale_scene_inner(nested, nested_size, true);
        }
        if rasters && let LayerContent::Exposure(exposure) = &mut layer.content {
            let target =
                crate::motion_blur::target_size(exposure.size, sx, sy, exposure.max_dimension);
            crate::motion_blur::resize(exposure, target);
            for source in exposure.sources_mut() {
                crate::camera::prepare_rasters(source);
            }
        }
        if let Some(matte) = &mut layer.matte {
            if let Some(backdrop) = &mut matte.backdrop {
                scale_scene_inner(backdrop, target, rasters);
            }
            let mut source = Scene {
                size: scene.size,
                background: [0.0; 4],
                layers: std::mem::take(&mut matte.layers),
            };
            scale_scene_inner(&mut source, target, rasters);
            matte.layers = source.layers;
        }
        if let Some(style) = &mut layer.style {
            style.scale(sx, sy);
        }
        // Effect sizes are in canvas pixels too.
        if let LayerContent::Effect(effect) = &mut layer.content {
            effect.feather *= s;
            match &mut effect.kind {
                EffectKind::Blur { radius } => *radius *= s,
                EffectKind::Pixelate { block } => *block *= s,
                EffectKind::Highlight { .. }
                | EffectKind::Spotlight { .. }
                | EffectKind::Magnify { .. } => {}
            }
        }
    }
    scene.size = target;
}

/// How a clip maps timeline time to the media time to decode: the one formula that
/// preview workers and export share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMap {
    /// Outer-to-inner group clocks; each keeps its own exact rounding and clamp.
    pub parents: Vec<SourceMap>,
    pub start: Time,
    pub source_in: Time,
    pub speed: Speed,
    /// Media times are clamped into `min..=max`.
    pub min: Time,
    pub max: Time,
    /// Pictures show their only frame at every time.
    pub image: bool,
}

impl SourceMap {
    pub fn of(project: &Project, clip: &Clip) -> Self {
        let image = clip
            .source
            .media_id()
            .and_then(|m| project.media(m))
            .is_some_and(|m| m.info.kind() == Some(MediaKind::Image));
        // Inside the clip this stays within its range; transitions between clips show
        // media beyond the cut (at the clip's speed) where the file has it, otherwise
        // the edge frame. Stills show their frame everywhere.
        let out = clip.source_out();
        let min = Time::ZERO.min(clip.source_in);
        let max = clip.source_len.map_or(out, |len| len.max(out)) - Time(1);
        Self {
            parents: Vec::new(),
            start: clip.start,
            source_in: clip.source_in,
            speed: clip.speed,
            min,
            max: max.max(min),
            image,
        }
    }

    /// Media time to decode at timeline time `t`: `Clip::source_time`, clamped.
    pub fn at(&self, t: Time) -> Time {
        if self.image {
            return Time::ZERO;
        }
        let local = self.parents.iter().fold(t, |time, parent| parent.at(time));
        (self.source_in + self.speed.source_len(local - self.start)).clamp(self.min, self.max)
    }

    pub(crate) fn factor(&self) -> f64 {
        self.parents
            .iter()
            .fold(self.speed.factor(), |factor, parent| {
                factor * parent.speed.factor()
            })
    }

    /// Final reachable picture, including an ancestor's end clamp.
    pub(crate) fn upper(&self) -> Time {
        let Some((first, rest)) = self.parents.split_first() else {
            return self.max;
        };
        let time = rest.iter().fold(first.max, |time, parent| parent.at(time));
        (self.source_in + self.speed.source_len(time - self.start)).clamp(self.min, self.max)
    }
}

/// Source time to decode for `clip` at timeline time `t` (still images: always 0).
pub fn source_time(project: &Project, clip: &Clip, t: Time) -> Time {
    SourceMap::of(project, clip).at(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::timeline::Edge;
    use ct_model::transition::Transition;
    use ct_model::{Clip, MediaId, MediaInfo, MediaItem, VideoStreamInfo};
    use std::path::{Path, PathBuf};

    fn project_with_video(size: [u32; 2], rotation: i32) -> (Project, ClipId) {
        let mut p = Project::default();
        p.media.push(MediaItem {
            id: MediaId(1),
            path: "v.mp4".into(),
            name: "v.mp4".into(),
            info: MediaInfo {
                duration: Time::from_seconds(10.0),
                container: "mp4".into(),
                video: vec![VideoStreamInfo {
                    index: 0,
                    width: size[0],
                    height: size[1],
                    frame_rate: None,
                    codec: "h264".into(),
                    pixel_format: "yuv420p".into(),
                    rotation,
                    bit_rate: None,
                    title: None,
                }],
                audio: vec![],
                file_size: 0,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        let clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            },
            Time::ZERO,
            Some(Time::from_seconds(10.0)),
        );
        let id = p.timeline.insert_clip(0, clip).unwrap();
        (p, id)
    }

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01
    }

    #[test]
    fn fitting() {
        assert_eq!(fitted_size([3840, 2160], [1920, 1080]), [1920.0, 1080.0]);
        assert_eq!(
            fitted_size([1280, 720], [1920, 1080]),
            [1280.0, 720.0],
            "never upscaled"
        );
        assert_eq!(fitted_size([1080, 1920], [1920, 1080]), [607.5, 1080.0]);
    }

    #[test]
    fn default_placement_fills_the_canvas() {
        let (p, id) = project_with_video([3840, 2160], 0);
        let clip = p.timeline.clip(id).unwrap();
        let pl = placement(&p, clip, 0, Time::from_seconds(1.0)).unwrap();
        let [tl, _, br, _] = pl.transform.corners();
        assert!(
            close(tl, [0.0, 0.0]) && close(br, [1920.0, 1080.0]),
            "{tl:?} {br:?}"
        );
        assert_eq!(pl.uv, Layer::FULL_UV);
    }

    #[test]
    fn transform_keyframes_and_crop() {
        let (mut p, id) = project_with_video([1920, 1080], 0);
        {
            let r = p.timeline.find(id).unwrap();
            let clip = &mut p.timeline.tracks[r.track].clips[r.index];
            clip.transform.scale.value = 0.5;
            clip.transform.position.set_at(Time::ZERO, [0.0, 0.0], true);
            clip.transform
                .position
                .set_at(Time::from_seconds(2.0), [100.0, 0.0], true);
            clip.transform.position.keyframes[0].easing = ct_model::Easing::Linear;
            clip.transform.crop = ct_model::Animatable::constant([0.5, 0.0, 0.0, 0.0]);
        }
        let clip = p.timeline.clip(id).unwrap();
        let pl = placement(&p, clip, 0, Time::from_seconds(1.0)).unwrap();
        // Half size, moved 50 px right at t = 1 s, left half cropped away.
        let [tl, _, br, _] = pl.transform.corners();
        assert!(close(tl, [960.0 + 50.0, 270.0]), "{tl:?}");
        assert!(close(br, [960.0 + 50.0 + 480.0, 810.0]), "{br:?}");
        assert_eq!(pl.uv, [0.5, 0.0, 1.0, 1.0]);
        let [ftl, ..] = pl.full_transform.corners();
        assert!(close(ftl, [480.0 + 50.0, 270.0]));
    }

    #[test]
    fn rotated_media_appears_upright() {
        // A portrait phone video stored as 1920×1080 with 90° rotation metadata.
        let (p, id) = project_with_video([1920, 1080], 90);
        let clip = p.timeline.clip(id).unwrap();
        let pl = placement(&p, clip, 0, Time::ZERO).unwrap();
        // Displayed 1080×1920, fitted into 1920×1080 -> 607.5×1080, centred.
        let corners = pl.transform.corners();
        let xs: Vec<f32> = corners.iter().map(|c| c[0]).collect();
        let ys: Vec<f32> = corners.iter().map(|c| c[1]).collect();
        let width = xs.iter().cloned().fold(f32::MIN, f32::max)
            - xs.iter().cloned().fold(f32::MAX, f32::min);
        let height = ys.iter().cloned().fold(f32::MIN, f32::max)
            - ys.iter().cloned().fold(f32::MAX, f32::min);
        assert!(
            (width - 607.5).abs() < 0.1 && (height - 1080.0).abs() < 0.1,
            "{width} × {height}"
        );
    }

    #[test]
    fn hidden_tracks_and_hit_testing() {
        let (mut p, id) = project_with_video([1920, 1080], 0);
        let red = p
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(5.0),
                    ClipSource::Color([255, 0, 0, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        {
            let r = p.timeline.find(red).unwrap();
            p.timeline.tracks[r.track].clips[r.index]
                .transform
                .scale
                .value = 0.25;
        }
        let t = Time::from_seconds(1.0);
        assert_eq!(hit_test(&p, t, [960.0, 540.0]), Some(red), "top layer wins");
        assert_eq!(hit_test(&p, t, [10.0, 10.0]), Some(id));
        p.timeline.tracks[1].hidden = true;
        assert_eq!(hit_test(&p, t, [960.0, 540.0]), Some(id));
        let scene = build_scene(&p, t, 1.0, &mut SceneCache::new(), |_| None);
        assert!(
            scene.layers.is_empty(),
            "media frames not decoded yet are skipped"
        );
    }

    #[test]
    fn scene_scaling() {
        let (p, _) = project_with_video([1920, 1080], 0);
        let scene = build_scene(&p, Time::ZERO, 1.0, &mut SceneCache::new(), |key| {
            Some(ImageData {
                key: key.0,
                serial: 1,
                width: 1,
                height: 1,
                rgba: std::sync::Arc::new(vec![0; 4]),
            })
        });
        let scaled = scale_scene(scene, [960, 540]);
        let [_, _, br, _] = scaled.layers[0].transform.corners();
        assert!(close(br, [960.0, 540.0]));
    }

    #[test]
    fn annotations_become_image_and_effect_layers() {
        use ct_model::Annotation;
        use ct_model::annotation::{EffectKind as Fx, ShapeKind};
        let mut p = Project::default();
        let mut shape = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Annotation(Box::new(Annotation::shape(
                ShapeKind::Rectangle,
                [255, 0, 0, 255],
            ))),
            Time::ZERO,
            None,
        );
        shape.transform.scale.value = 2.0;
        shape.transform.position.value = [100.0, 0.0];
        let blur = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Annotation(Box::new(Annotation::effect(Fx::Blur))),
            Time::ZERO,
            None,
        );
        let shape_id = p.timeline.insert_clip(0, shape).unwrap();
        p.timeline.insert_clip(1, blur).unwrap();

        // Selection uses the box: 600×300 at scale 2, centred 100 px right.
        let pl = placement(&p, p.timeline.clip(shape_id).unwrap(), 0, Time::ZERO).unwrap();
        let [tl, _, br, _] = pl.full_transform.corners();
        assert!(
            close(tl, [460.0, 240.0]) && close(br, [1660.0, 840.0]),
            "{tl:?} {br:?}"
        );

        let mut cache = SceneCache::new();
        let scene = build_scene(&p, Time::ZERO, 0.5, &mut cache, |_| None);
        assert_eq!(scene.layers.len(), 2);
        let LayerContent::PremultipliedImage(image) = &scene.layers[0].content else {
            panic!("drawn annotation");
        };
        // Raster at scale 2 × 0.5 = 1: box plus 2 px margin.
        assert_eq!((image.width, image.height), (604, 304));
        let [tl, _, br, _] = scene.layers[0].transform.corners();
        assert!(
            close(tl, [456.0, 236.0]) && close(br, [1664.0, 844.0]),
            "margin grows the quad"
        );
        assert!(matches!(
            scene.layers[1].content,
            LayerContent::Effect(Effect {
                kind: EffectKind::Blur { radius: 24.0 },
                ..
            })
        ));
        let scaled = scale_scene(scene, [960, 540]);
        assert!(matches!(
            scaled.layers[1].content,
            LayerContent::Effect(Effect {
                kind: EffectKind::Blur { radius: 12.0 },
                ..
            })
        ));
    }

    #[test]
    fn transitions_between_clips_overlap_the_cut() {
        use ct_model::timeline::Edge;
        use ct_model::transition::{Direction, Transition, TransitionKind};
        let mut p = Project::default();
        let color = |start: f64, rgba| {
            Clip::new(
                Time::from_seconds(start),
                Time::from_seconds(4.0),
                ClipSource::Color(rgba),
                Time::ZERO,
                None,
            )
        };
        let a = p
            .timeline
            .insert_clip(0, color(0.0, [255, 0, 0, 255]))
            .unwrap();
        let b = p
            .timeline
            .insert_clip(0, color(4.0, [0, 0, 255, 255]))
            .unwrap();
        let push = Transition {
            easing: None,
            kind: TransitionKind::Push(Direction::Left),
            duration: Time::from_seconds(2.0),
        };
        p.timeline.set_transition(a, Edge::End, Some(push)).unwrap();
        let ids = |t: f64| -> Vec<ClipId> {
            visible_clips(&p, Time::from_seconds(t))
                .iter()
                .map(|(_, c)| c.id)
                .collect()
        };
        assert_eq!(ids(2.9), vec![a]);
        assert_eq!(ids(3.5), vec![a, b], "both during the transition");
        assert_eq!(ids(4.5), vec![a, b]);
        assert_eq!(ids(5.0), vec![b]);
        // Half way (at the cut): each clip pushed by half the canvas width.
        let t = Time::from_seconds(4.0);
        let pa = placement(&p, p.timeline.clip(a).unwrap(), 0, t).unwrap();
        let pb = placement(&p, p.timeline.clip(b).unwrap(), 0, t).unwrap();
        assert!(
            close(pa.transform.apply(0.5, 0.5), [0.0, 540.0]),
            "{:?}",
            pa.transform
        );
        assert!(close(pb.transform.apply(0.5, 0.5), [1920.0, 540.0]));

        // A single fade-in at the start of a: half transparent after half a second.
        p.timeline
            .set_transition(
                a,
                Edge::Start,
                Some(Transition {
                    easing: None,
                    kind: TransitionKind::Fade,
                    duration: Time::from_seconds(1.0),
                }),
            )
            .unwrap();
        let pa = placement(&p, p.timeline.clip(a).unwrap(), 0, Time::from_seconds(0.5)).unwrap();
        assert!((pa.opacity - 0.5).abs() < 1e-3, "{}", pa.opacity);
    }

    #[test]
    fn media_beyond_the_cut_is_used_for_transitions() {
        let (p, id) = project_with_video([1920, 1080], 0);
        let clip = p.timeline.clip(id).unwrap();
        // The clip shows 0–5 s of a 10 s file.
        assert_eq!(
            source_time(&p, clip, Time::from_seconds(5.5)),
            Time::from_seconds(5.5)
        );
        assert_eq!(source_time(&p, clip, Time::from_seconds(-1.0)), Time::ZERO);
    }

    fn clip_mut(p: &mut Project, id: ClipId) -> &mut Clip {
        let r = p.timeline.find(id).unwrap();
        &mut p.timeline.tracks[r.track].clips[r.index]
    }

    fn set_start_transition(p: &mut Project, id: ClipId, kind: TransitionKind) {
        let transition = Transition {
            easing: None,
            kind,
            duration: Time::from_seconds(1.0),
        };
        p.timeline
            .set_transition(id, Edge::Start, Some(transition))
            .unwrap();
    }

    /// A decoded frame for every media clip (its pixels do not matter here).
    fn any_frame(key: ClipId) -> Option<ImageData> {
        Some(ImageData {
            key: key.0,
            serial: 1,
            width: 1,
            height: 1,
            rgba: std::sync::Arc::new(vec![0; 4]),
        })
    }

    /// Lengths of a layer's u and v edges.
    fn layer_size(layer: &Layer) -> [f32; 2] {
        let t = &layer.transform;
        [t.a.hypot(t.b), t.c.hypot(t.d)]
    }

    /// A red 600×300 rectangle annotation from 0 to 5 s.
    fn project_with_shape() -> (Project, ClipId) {
        use ct_model::Annotation;
        use ct_model::annotation::ShapeKind;
        let mut p = Project::default();
        let shape = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Annotation(Box::new(Annotation::shape(
                ShapeKind::Rectangle,
                [255, 0, 0, 255],
            ))),
            Time::ZERO,
            None,
        );
        let id = p.timeline.insert_clip(0, shape).unwrap();
        (p, id)
    }

    /// A directory for test files, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("ct-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    /// Writes the cursor data of a 1920×1080 recording: shape 1 (`shape` pixels,
    /// hotspot at 2, 4) at (`x`, 540) for one second, and a left click at (100, 100)
    /// after half a second.
    fn write_cursor(path: &Path, shape: [u32; 2], x: f32) {
        use ct_model::cursor::{CursorImage, CursorRecord, CursorWriter, MouseButton};
        let file = std::fs::File::create(path).unwrap();
        let mut writer = CursorWriter::new(file, 1920, 1080).unwrap();
        writer
            .image(
                1,
                &CursorImage {
                    width: shape[0],
                    height: shape[1],
                    hotspot: [2, 4],
                    rgba: vec![255; (shape[0] * shape[1] * 4) as usize],
                },
            )
            .unwrap();
        for ms in [0, 1000] {
            writer
                .write(&CursorRecord::Move {
                    t: Time::from_millis(ms),
                    x,
                    y: 540.0,
                    image: 1,
                    visible: true,
                })
                .unwrap();
        }
        writer
            .write(&CursorRecord::Click {
                t: Time::from_millis(500),
                x: 100.0,
                y: 100.0,
                button: MouseButton::Left,
                down: true,
            })
            .unwrap();
        writer.flush().unwrap();
    }

    /// A 1920×1080 recording with the cursor data in `cursor`, from 0 to 5 s.
    fn project_with_recording(cursor: &Path) -> (Project, ClipId) {
        let (mut p, id) = project_with_video([1920, 1080], 0);
        p.media[0].cursor = Some(cursor.to_owned());
        (p, id)
    }

    #[test]
    fn recorded_cursor_and_effects_are_drawn_over_the_clip() {
        use ct_model::cursor_effects::{ClickRings, CursorHighlight};
        let dir = TempDir::new("cursor");
        let path = dir.0.join("rec.ctcursor");
        write_cursor(&path, [16, 24], 960.0);
        let (mut p, id) = project_with_recording(&path);
        {
            let clip = clip_mut(&mut p, id);
            clip.cursor.scale = 2.0;
            clip.cursor.highlight = Some(CursorHighlight::default());
            clip.cursor.clicks = Some(ClickRings::default());
        }
        let mut cache = SceneCache::new();
        let scene = build_scene(&p, Time::from_millis(600), 1.0, &mut cache, any_frame);
        // Clip, highlight, click ring, cursor.
        assert_eq!(scene.layers.len(), 4, "{:#?}", scene.layers);
        assert!(matches!(
            scene.layers[1].content,
            LayerContent::Effect(Effect {
                kind: EffectKind::Highlight { .. },
                ..
            })
        ));
        let ring = &scene.layers[2];
        assert!(matches!(ring.content, LayerContent::PremultipliedImage(_)));
        assert!(close(ring.transform.apply(0.5, 0.5), [100.0, 100.0]));
        assert!(ring.opacity > 0.0 && ring.opacity < 1.0, "fading");
        // Cursor at 2× size with its hotspot on the recorded position.
        let cursor = &scene.layers[3];
        assert!(close(
            cursor.transform.apply(0.0, 0.0),
            [960.0 - 4.0, 540.0 - 8.0]
        ));
        assert!(close(
            cursor.transform.apply(1.0, 1.0),
            [960.0 + 28.0, 540.0 + 40.0]
        ));

        // Hidden cursor, ring over: only the clip and the highlight remain.
        clip_mut(&mut p, id).cursor.hidden = true;
        let scene = build_scene(&p, Time::from_millis(990), 1.0, &mut cache, any_frame);
        assert_eq!(scene.layers.len(), 2);
    }

    #[test]
    fn cursor_shapes_of_different_recordings_are_kept_apart() {
        // Media ids restart in every project and shape ids in every recording: both
        // recordings are media 1 with shape 1. The editor keeps one cache across
        // projects.
        fn cursor_image(cursor: &Path, cache: &mut SceneCache) -> ImageData {
            let (p, _) = project_with_recording(cursor);
            let scene = build_scene(&p, Time::from_millis(200), 1.0, cache, any_frame);
            // Clip and cursor.
            assert_eq!(scene.layers.len(), 2, "{:#?}", scene.layers);
            match &scene.layers[1].content {
                LayerContent::Image(image) => image.clone(),
                other => panic!("cursor image expected: {other:?}"),
            }
        }
        let dir = TempDir::new("cursor-files");
        let (a, b) = (dir.0.join("a.ctcursor"), dir.0.join("b.ctcursor"));
        write_cursor(&a, [16, 24], 960.0);
        write_cursor(&b, [32, 32], 960.0);
        let mut cache = SceneCache::new();
        let first = cursor_image(&a, &mut cache);
        let second = cursor_image(&b, &mut cache);
        assert_eq!((first.width, first.height), (16, 24));
        assert_eq!((second.width, second.height), (32, 32));
        assert_ne!(first.key, second.key, "separate textures");
        let again = cursor_image(&a, &mut cache);
        assert_eq!((again.key, again.width), (first.key, 16));
    }

    #[test]
    fn reloaded_cursor_files_get_new_serials() {
        // The next project's cache loads the file again, and it may hold other shapes
        // by then: the compositor must not keep the texture of the old ones.
        let dir = TempDir::new("cursor-reload");
        let path = dir.0.join("rec.ctcursor");
        write_cursor(&path, [16, 24], 960.0);
        let shape = |cache: &mut SceneCache| cache.cursor_image(MediaId(1), &path, 1).unwrap();
        let mut cache = SceneCache::new();
        let first = shape(&mut cache);
        assert_eq!(shape(&mut cache).serial, first.serial, "cached");
        let reloaded = shape(&mut SceneCache::new());
        assert_eq!(reloaded.key, first.key);
        assert_ne!(reloaded.serial, first.serial);
    }

    #[test]
    fn cursor_spotlight_dims_only_its_clip() {
        use ct_model::Annotation;
        use ct_model::annotation::EffectKind as Fx;
        use ct_model::cursor_effects::CursorSpotlight;
        let dir = TempDir::new("cursor-spotlight");
        let path = dir.0.join("rec.ctcursor");
        write_cursor(&path, [16, 24], 960.0);
        let (mut p, id) = project_with_recording(&path);
        {
            let clip = clip_mut(&mut p, id);
            clip.transform.scale.value = 0.5;
            clip.cursor.spotlight = Some(CursorSpotlight::default());
            clip.cursor.hidden = true;
        }
        let spotlight = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Annotation(Box::new(Annotation::effect(Fx::Spotlight))),
            Time::ZERO,
            None,
        );
        p.timeline.insert_clip(1, spotlight).unwrap();
        let build = |p: &Project| {
            build_scene(
                p,
                Time::from_millis(200),
                1.0,
                &mut SceneCache::new(),
                any_frame,
            )
        };
        let spot = |layer: &Layer| layer.style.as_deref().and_then(|s| s.spotlight).unwrap();
        let near = |a: [f32; 4], b: [f32; 4]| (0..4).all(|i| (a[i] - b[i]).abs() < 1e-4);
        let scene = build(&p);
        // The cursor spotlight is part of the clip (which covers the middle quarter of
        // the canvas), an annotation spotlight darkens the whole canvas.
        let [clip, annotation] = &scene.layers[..] else {
            panic!("clip and annotation: {:#?}", scene.layers);
        };
        let [tl, _, br, _] = clip.transform.corners();
        assert!(close(tl, [480.0, 270.0]) && close(br, [1440.0, 810.0]));
        assert!(matches!(
            annotation.content,
            LayerContent::Effect(Effect {
                kind: EffectKind::Spotlight { .. },
                ..
            })
        ));
        // A circle of 120 recorded pixels around the cursor in the middle of the
        // 1920×1080 recording, its soft edge in canvas pixels (half a recorded one).
        let lit = spot(clip);
        let [rx, ry] = [120.0 / 1920.0, 120.0 / 1080.0];
        assert!(
            near(lit.rect, [0.5 - rx, 0.5 - ry, 0.5 + rx, 0.5 + ry]),
            "{lit:?}"
        );
        assert!((lit.feather - 120.0 * 0.35 * 0.5).abs() < 1e-3);
        assert_eq!(lit.dim, CursorSpotlight::default().dim);
        // Scaled to the output like the clip's other effects.
        let scaled = scale_scene(scene, [960, 540]);
        let lit = spot(&scaled.layers[0]);
        assert!((lit.feather - 120.0 * 0.35 * 0.25).abs() < 1e-3);

        // The rectangle is in the unit square of the cropped layer.
        clip_mut(&mut p, id).transform.crop = ct_model::Animatable::constant([0.25, 0.0, 0.0, 0.0]);
        let lit = spot(&build(&p).layers[0]);
        let u = |x: f32| (x - 0.25) / 0.75;
        assert!(
            near(lit.rect, [u(0.5 - rx), 0.5 - ry, u(0.5 + rx), 0.5 + ry]),
            "{lit:?}"
        );
    }

    #[test]
    fn cursor_spotlight_leaves_what_the_clip_cuts_away() {
        use ct_model::cursor_effects::CursorSpotlight;
        use ct_model::effects::{Mask, RoundedCorners};
        let gpu = match ct_render::headless_device() {
            Ok(gpu) => gpu,
            Err(err) => {
                eprintln!("skipping GPU test: {err}");
                return;
            }
        };
        let mut compositor = ct_render::Compositor::new(&gpu.device, &gpu.queue);
        let dir = TempDir::new("cursor-spotlight-shape");
        let path = dir.0.join("rec.ctcursor");
        // The cursor a quarter of the way across the recording.
        write_cursor(&path, [16, 24], 480.0);
        let (mut p, id) = project_with_recording(&path);
        p.settings.background = [255, 255, 255, 255];
        {
            let clip = clip_mut(&mut p, id);
            // The clip covers x 384..1536, y 216..864 of the canvas.
            clip.transform.scale.value = 0.6;
            clip.cursor.spotlight = Some(CursorSpotlight::default());
            clip.cursor.hidden = true;
        }
        let grey = |key: ClipId| {
            Some(ImageData {
                key: key.0,
                serial: 1,
                width: 1,
                height: 1,
                rgba: std::sync::Arc::new(vec![128, 128, 128, 255]),
            })
        };
        let mut render = |p: &Project| {
            let scene = build_scene(p, Time::from_millis(200), 1.0, &mut SceneCache::new(), grey);
            let target = ct_render::RenderTarget::new(&gpu.device, scene.size);
            compositor.render(&scene, &target);
            let rgba = target.read_rgba(&gpu.device, &gpu.queue);
            move |x: usize, y: usize| {
                let i = (y * 1920 + x) * 4;
                [rgba[i], rgba[i + 1], rgba[i + 2]]
            }
        };
        let dimmed = |px: [u8; 3]| px.iter().all(|&v| (50..=66).contains(&v));

        // Rounded corners: the cut corner keeps the background.
        clip_mut(&mut p, id).effects.corners = Some(RoundedCorners { radius: 48.0 });
        let px = render(&p);
        assert_eq!(px(386, 218), [255; 3], "cut corner");
        assert_eq!(px(300, 100), [255; 3], "outside the clip");
        assert_eq!(px(672, 540), [128; 3], "in the spotlight");
        assert!(
            dimmed(px(1400, 300)),
            "rest of the clip: {:?}",
            px(1400, 300)
        );

        // A mask keeping the left half: the masked-away half keeps the background.
        {
            let clip = clip_mut(&mut p, id);
            clip.effects.corners = None;
            clip.effects.mask = Some(Mask {
                rect: [0.0, 0.0, 0.5, 1.0],
                ..Mask::default()
            });
        }
        let px = render(&p);
        assert_eq!(px(1400, 540), [255; 3], "masked away");
        assert_eq!(px(672, 540), [128; 3], "in the spotlight");
        assert!(dimmed(px(500, 300)), "rest of the clip: {:?}", px(500, 300));
    }

    #[test]
    fn fading_framed_clips_keep_their_spotlight_and_large_shadow_in_place() {
        use ct_model::cursor_effects::CursorSpotlight;
        use ct_model::effects::{DeviceFrame, DropShadow};
        let gpu = match ct_render::headless_device() {
            Ok(gpu) => gpu,
            Err(err) => {
                eprintln!("skipping GPU test: {err}");
                return;
            }
        };
        let mut compositor = ct_render::Compositor::new(&gpu.device, &gpu.queue);
        let dir = TempDir::new("framed-spotlight-shadow");
        let path = dir.0.join("rec.ctcursor");
        // The cursor a quarter of the way across the recording.
        write_cursor(&path, [16, 24], 480.0);
        let (mut p, id) = project_with_recording(&path);
        // A 960 × 540 canvas drawn at 1920 × 1080: the output doubles every size.
        p.settings.canvas = [960, 540];
        p.settings.background = [255, 255, 255, 255];
        let spotlight = Some(CursorSpotlight::default());
        // The largest shadow the panel offers.
        let shadow = Some(DropShadow {
            blur: 150.0,
            ..DropShadow::default()
        });
        {
            let clip = clip_mut(&mut p, id);
            // In the output the screen covers x 384..1536, y 216..864, and the laptop
            // around it about 277..1643 × 180..926 (its lid starts at x 361).
            clip.transform.scale.value = 0.6;
            clip.transform.opacity.value = 0.5;
            clip.effects.device_frame = Some(DeviceFrame::default());
            clip.effects.shadow = shadow;
            clip.cursor.spotlight = spotlight;
            clip.cursor.hidden = true;
        }
        let grey = |key: ClipId| {
            Some(ImageData {
                key: key.0,
                serial: 1,
                width: 1,
                height: 1,
                rgba: std::sync::Arc::new(vec![128, 128, 128, 255]),
            })
        };
        let size = [1920, 1080];
        let mut render = |p: &Project| {
            let scene = build_scene(p, Time::from_millis(200), 2.0, &mut SceneCache::new(), grey);
            let scene = scale_scene(scene, size);
            let target = ct_render::RenderTarget::new(&gpu.device, size);
            compositor.render(&scene, &target);
            (scene, target.read_rgba(&gpu.device, &gpu.queue))
        };
        let px = |rgba: &[u8], x: usize, y: usize| {
            let i = (y * 1920 + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2]]
        };
        let (scene, faded) = render(&p);
        // The shadow comes from the device's silhouette inside the clip's group, and is
        // large enough for the blur to run on a reduced copy (over 50 texels).
        let stand_in = scene
            .layers
            .iter()
            .find(|l| l.style.as_ref().is_some_and(|s| s.underlay_only))
            .expect("the device's silhouette");
        let blur = stand_in.style.as_ref().unwrap().shadow.unwrap().blur;
        assert!(blur / 3.0 > 50.0, "shadow blur {blur}");
        assert!(scene.layers.iter().all(|l| l.group.is_some()));
        let mut changed = |p: &Project, change: &dyn Fn(&mut Clip)| {
            let mut p = p.clone();
            change(clip_mut(&mut p, id));
            render(&p).1
        };
        let no_shadow = changed(&p, &|c| c.effects.shadow = None);
        let no_spotlight = changed(&p, &|c| c.cursor.spotlight = None);
        let opaque = changed(&p, &|c| c.transform.opacity.value = 1.0);

        // No shadow anywhere in the screen opening, not even along the bezel.
        for y in 222..859 {
            for x in 390..1531 {
                let (a, b) = (px(&faded, x, y), px(&no_shadow, x, y));
                assert!(
                    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1),
                    "shadow in the screen at {x},{y}: {a:?} vs {b:?}"
                );
            }
        }
        // The spotlight dims the clip's picture: lit around the cursor, darker elsewhere,
        // both at half opacity over white.
        let lit = px(&faded, 672, 540);
        let dimmed = px(&faded, 1400, 300);
        assert!(lit.iter().all(|&v| (189..=194).contains(&v)), "lit {lit:?}");
        assert!(
            dimmed.iter().all(|&v| (152..=160).contains(&v)),
            "dimmed {dimmed:?}"
        );
        assert_eq!(px(&no_spotlight, 1400, 300), lit, "without the spotlight");
        // Outside the screen (bezel, deck, shadow, canvas) it changes nothing.
        let outside = [
            (960, 200),
            (960, 900),
            (300, 900),
            (330, 540),
            (960, 960),
            (1700, 540),
            (960, 140),
            (60, 60),
        ];
        for (x, y) in outside {
            assert_eq!(
                px(&faded, x, y),
                px(&no_spotlight, x, y),
                "spotlight outside the screen at {x},{y}"
            );
        }
        // Around the device the shadow fades with the clip: half as dark at half opacity.
        for (x, y) in [(330, 540), (960, 945), (960, 990), (1600, 600)] {
            assert_eq!(px(&no_shadow, x, y), [255; 3], "canvas at {x},{y}");
            let dark = |rgba: &[u8]| 255.0 - px(rgba, x, y)[0] as f32;
            let (full, half) = (dark(&opaque), dark(&faded));
            eprintln!("shadow at {x},{y}: {full} at full opacity, {half} at half");
            assert!(full > 15.0, "shadow at {x},{y}: {full}");
            assert!(
                (half - full / 2.0).abs() <= 1.5,
                "shadow at {x},{y}: {half} at half of {full}"
            );
        }
    }

    #[test]
    fn cursor_overlays_fade_through_black_with_the_clip() {
        use ct_model::cursor_effects::{
            ClickRings, CursorHighlight, CursorMagnify, CursorSpotlight,
        };
        let dir = TempDir::new("cursor-fade");
        let path = dir.0.join("rec.ctcursor");
        write_cursor(&path, [16, 24], 960.0);
        let (mut p, id) = project_with_recording(&path);
        {
            let clip = clip_mut(&mut p, id);
            clip.cursor.spotlight = Some(CursorSpotlight::default());
            clip.cursor.magnify = Some(CursorMagnify::default());
            clip.cursor.highlight = Some(CursorHighlight::default());
            clip.cursor.clicks = Some(ClickRings {
                left: [255, 255, 255, 255],
                ..ClickRings::default()
            });
        }
        set_start_transition(&mut p, id, TransitionKind::FadeThroughBlack);
        let scene = build_scene(
            &p,
            Time::from_millis(600),
            1.0,
            &mut SceneCache::new(),
            any_frame,
        );
        let [clip, magnify, highlight, ring, cursor] = &scene.layers[..] else {
            panic!("clip, two effects, ring and cursor: {:#?}", scene.layers);
        };
        let fade = clip.fade;
        let k = fade[3];
        assert!(fade[..3] == [0.0; 3] && k > 0.1 && k < 0.9, "{fade:?}");
        // The spotlight darkens the clip's picture, which then fades.
        assert!(clip.style.as_ref().is_some_and(|s| s.spotlight.is_some()));
        // Tinting fades out; the magnifier shows the faded clip anyway.
        assert!((highlight.opacity - (1.0 - k)).abs() < 1e-5);
        assert_eq!(magnify.opacity, 1.0);
        // The white ring and the cursor go black with the clip.
        let grey = 1.0 - k;
        assert!(
            ring.fade[..3].iter().all(|v| (v - grey).abs() < 1e-5) && ring.fade[3] == 1.0,
            "{:?}",
            ring.fade
        );
        assert_eq!(cursor.fade, fade);
    }

    #[test]
    fn cursor_is_hidden_where_a_wipe_hides_the_clip() {
        use ct_model::cursor_effects::CursorHighlight;
        use ct_model::transition::Direction;
        let dir = TempDir::new("cursor-wipe");
        let layers = |x: f32| {
            let path = dir.0.join(format!("{x}.ctcursor"));
            write_cursor(&path, [16, 24], x);
            let (mut p, id) = project_with_recording(&path);
            clip_mut(&mut p, id).cursor.highlight = Some(CursorHighlight::default());
            set_start_transition(&mut p, id, TransitionKind::Wipe(Direction::Right));
            // About a fifth of the clip is revealed, from the left.
            let t = Time::from_millis(300);
            build_scene(&p, t, 1.0, &mut SceneCache::new(), any_frame)
                .layers
                .len()
        };
        assert_eq!(layers(1536.0), 1, "only the clip: the cursor is wiped away");
        assert_eq!(layers(192.0), 3, "clip, highlight and cursor");
    }

    #[test]
    fn cursor_is_hidden_where_a_mask_hides_the_clip() {
        use ct_model::cursor_effects::CursorHighlight;
        use ct_model::effects::Mask;
        let dir = TempDir::new("cursor-mask");
        let layers = |x: f32, invert: bool| {
            let path = dir.0.join(format!("{x}.ctcursor"));
            write_cursor(&path, [16, 24], x);
            let (mut p, id) = project_with_recording(&path);
            let clip = clip_mut(&mut p, id);
            clip.cursor.highlight = Some(CursorHighlight::default());
            // Keeps the left half of the recording.
            clip.effects.mask = Some(Mask {
                rect: [0.0, 0.0, 0.5, 1.0],
                invert,
                ..Mask::default()
            });
            build_scene(
                &p,
                Time::from_millis(200),
                1.0,
                &mut SceneCache::new(),
                any_frame,
            )
            .layers
            .len()
        };
        assert_eq!(layers(1536.0, false), 1, "only the clip: masked out");
        assert_eq!(layers(192.0, false), 3, "clip, highlight and cursor");
        assert_eq!(layers(1536.0, true), 3, "the inverted mask keeps the right");
        assert_eq!(layers(192.0, true), 1);
    }

    #[test]
    fn click_rings_share_one_image_colored_per_layer() {
        use ct_model::cursor_effects::ClickRings;
        let dir = TempDir::new("cursor-rings");
        let path = dir.0.join("rec.ctcursor");
        write_cursor(&path, [16, 24], 960.0);
        let (mut p, id) = project_with_recording(&path);
        let mut cache = SceneCache::new();
        let mut ring = |left: [u8; 4]| {
            clip_mut(&mut p, id).cursor.clicks = Some(ClickRings {
                left,
                ..ClickRings::default()
            });
            let scene = build_scene(&p, Time::from_millis(600), 1.0, &mut cache, any_frame);
            // Clip, ring, cursor.
            assert_eq!(scene.layers.len(), 3, "{:#?}", scene.layers);
            scene.layers[1].clone()
        };
        let red = ring([255, 0, 0, 255]);
        let blue = ring([0, 0, 255, 128]);
        // Changing the color (every frame while a color picker is dragged) reuses the
        // image.
        let image = |layer: &Layer| match &layer.content {
            LayerContent::PremultipliedImage(image) => (image.key, image.serial),
            other => panic!("ring image expected: {other:?}"),
        };
        assert_eq!(image(&red), image(&blue));
        assert_eq!(red.fade, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(blue.fade, [0.0, 0.0, 1.0, 1.0]);
        assert!((blue.opacity / red.opacity - 128.0 / 255.0).abs() < 1e-5);
    }

    #[test]
    fn wiped_annotations_are_cut_not_stretched() {
        use ct_model::transition::Direction;
        let (mut p, id) = project_with_shape();
        set_start_transition(&mut p, id, TransitionKind::Wipe(Direction::Right));
        // Half way the left half of the image (the box plus a 2 px margin) is drawn at
        // its own size.
        let t = Time::from_millis(500);
        let scene = build_scene(&p, t, 1.0, &mut SceneCache::new(), |_| None);
        let layer = &scene.layers[0];
        assert_eq!(layer.uv, [0.0, 0.0, 0.5, 1.0]);
        let [tl, _, br, _] = layer.transform.corners();
        assert!(
            close(tl, [658.0, 388.0]) && close(br, [960.0, 692.0]),
            "{tl:?} {br:?}"
        );
    }

    #[test]
    fn zoom_transitions_scale_drawn_annotations() {
        let (mut p, id) = project_with_shape();
        let t = Time::from_millis(500);
        let size = |p: &Project| {
            let scene = build_scene(p, t, 1.0, &mut SceneCache::new(), |_| None);
            layer_size(&scene.layers[0])
        };
        let plain = size(&p);
        assert!(close(plain, [604.0, 304.0]), "{plain:?}");
        set_start_transition(&mut p, id, TransitionKind::Zoom);
        // Half way the clip has grown from 70 % to 85 % of its size, like its box.
        let zoomed = size(&p);
        assert!(close(zoomed, plain.map(|v| v * 0.85)), "{zoomed:?}");
        let pl = placement(&p, p.timeline.clip(id).unwrap(), 0, t).unwrap();
        assert!((pl.scale - 0.85).abs() < 1e-5);
        assert!(close(
            [pl.full_transform.a, pl.full_transform.d],
            [600.0 * 0.85, 300.0 * 0.85]
        ));
    }

    #[test]
    fn source_maps_follow_the_speed() {
        let (mut p, id) = project_with_video([1920, 1080], 0);
        let s = Time::from_seconds;
        {
            let clip = clip_mut(&mut p, id);
            clip.start = s(2.0);
            clip.source_in = s(1.0);
            clip.duration = s(4.0);
            clip.speed = Speed::from_factor(2.0);
        }
        let clip = p.timeline.clip(id).unwrap().clone();
        let map = SourceMap::of(&p, &clip);
        assert_eq!(map.at(s(3.0)), s(3.0));
        assert_eq!(map.at(s(5.5)), s(8.0));
        // Before the clip (a transition into it): media before the in point.
        assert_eq!(map.at(s(1.5)), Time::ZERO);
        assert_eq!(map.at(s(0.0)), Time::ZERO, "clamped to the media's start");
        // After the clip: media beyond the out point, up to the media's end.
        assert_eq!(map.at(s(6.5)), s(10.0) - Time(1));
        assert_eq!(map.at(s(6.25)), s(9.5));
        for t in [1.0, 2.0, 3.3, 5.9] {
            assert_eq!(map.at(s(t)), source_time(&p, &clip, s(t)), "{t}");
        }
        // Slow motion within the clip.
        clip_mut(&mut p, id).speed = Speed::from_factor(0.5);
        let clip = p.timeline.clip(id).unwrap().clone();
        assert_eq!(source_time(&p, &clip, s(4.0)), s(2.0));
        // A still shows its frame everywhere, also around it.
        clip_mut(&mut p, id).speed = Speed::STILL;
        let clip = p.timeline.clip(id).unwrap().clone();
        for t in [0.0, 2.0, 4.0, 9.0] {
            assert_eq!(source_time(&p, &clip, s(t)), s(1.0), "{t}");
        }
    }

    #[test]
    fn source_maps_of_media_without_a_length_end_with_the_clip() {
        let (mut p, id) = project_with_video([1920, 1080], 0);
        let s = Time::from_seconds;
        {
            let clip = clip_mut(&mut p, id);
            clip.source_len = None;
            clip.speed = Speed::from_factor(2.0);
        }
        let clip = p.timeline.clip(id).unwrap().clone();
        // 5 s at 2× play 10 s of media: the last instant is the out point's.
        assert_eq!(source_time(&p, &clip, s(7.0)), s(10.0) - Time(1));
        // Pictures always show their frame.
        p.media[0].info.is_still_image = true;
        assert!(SourceMap::of(&p, &clip).image);
        assert_eq!(source_time(&p, &clip, s(3.0)), Time::ZERO);
    }

    #[test]
    fn click_rings_last_their_timeline_length_at_any_speed() {
        use ct_model::cursor_effects::ClickRings;
        let dir = TempDir::new("cursor-rings-speed");
        let path = dir.0.join("rec.ctcursor");
        write_cursor(&path, [16, 24], 960.0);
        let (mut p, id) = project_with_recording(&path);
        {
            let clip = clip_mut(&mut p, id);
            clip.cursor.clicks = Some(ClickRings::default());
            clip.speed = Speed::from_factor(2.0);
        }
        let mut cache = SceneCache::new();
        // The click at 0.5 s of the recording plays at 0.25 s; its ring lasts 0.45 s.
        let mut rings = |p: &Project, ms: i64| {
            let scene = build_scene(p, Time::from_millis(ms), 1.0, &mut cache, any_frame);
            scene
                .layers
                .iter()
                .filter(|l| matches!(l.content, LayerContent::PremultipliedImage(_)))
                .count()
                - 1
        };
        assert_eq!(rings(&p, 200), 0, "before the click");
        assert_eq!(rings(&p, 250 + 400), 1, "0.4 s after it");
        assert_eq!(rings(&p, 250 + 460), 0, "over after 0.45 s");
        // Slow motion: the same.
        clip_mut(&mut p, id).speed = Speed::from_factor(0.5);
        assert_eq!(rings(&p, 1000 + 400), 1);
        assert_eq!(rings(&p, 1000 + 460), 0);
        // A still of the moment just after the click draws no ring: nothing happens in
        // a frozen picture.
        {
            let clip = clip_mut(&mut p, id);
            clip.speed = Speed::STILL;
            clip.source_in = Time::from_millis(600);
            clip.source = ClipSource::Media {
                media: ct_model::MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            };
        }
        assert_eq!(rings(&p, 100), 0);
        assert_eq!(rings(&p, 3000), 0);
    }

    #[test]
    fn source_times_are_clamped_to_the_clip() {
        let (p, id) = project_with_video([1920, 1080], 0);
        let clip = p.timeline.clip(id).unwrap();
        assert_eq!(
            source_time(&p, clip, Time::from_seconds(2.0)),
            Time::from_seconds(2.0)
        );
        assert!(source_time(&p, clip, Time::from_seconds(12.0)) < Time::from_seconds(10.0));
    }

    #[test]
    fn custom_color_cursor_reuses_edited_source_clock_through_crop_rotation_and_group() {
        use ct_model::cursor::{CursorRecord, CursorWriter};
        use ct_model::custom_color::CustomColorPackage;
        use ct_render::custom_color::RecordedCursor;
        let directory = TempDir::new("custom-color-cursor-clock");
        let path = directory.0.join("generated.ctcursor");
        let mut writer =
            CursorWriter::new(std::fs::File::create(&path).unwrap(), 1920, 1080).unwrap();
        for (ms, x, y) in [(0, 0.0, 0.0), (4000, 1920.0, 1080.0)] {
            writer
                .write(&CursorRecord::Move {
                    t: Time::from_millis(ms),
                    x,
                    y,
                    image: 0,
                    visible: true,
                })
                .unwrap();
        }
        writer.flush().unwrap();
        drop(writer);
        let (mut p, id) = project_with_video([1920, 1080], 90);
        p.media[0].cursor = Some(path);
        let clip = clip_mut(&mut p, id);
        clip.source_in = Time::from_millis(1000);
        clip.duration = Time::from_millis(2000);
        clip.speed = ct_model::Speed::from_factor(2.0);
        clip.cursor.smoothing = 0.0;
        clip.cursor.hidden = true;
        clip.cursor
            .path
            .set_point(Time::from_millis(2000), Some([0.75, 0.25]))
            .unwrap();
        clip.transform.crop.value = [0.2, 0.1, 0.2, 0.1];
        clip.transform.rotation.value = 35.0;
        clip.effects.custom_color = Some(CustomColorPackage::parse(br#"{"version":1,"profile":"clip-color-cursor-v1","name":"Cursor signal","author":"Generated","license":"CC0-1.0","expression":"vec3f(cursor, cursor_available)","parameters":[],"required_capabilities":["recorded-cursor"]}"#).unwrap().defaults());
        fn input(layers: &[Layer]) -> Option<RecordedCursor> {
            layers.iter().find_map(|layer| {
                layer
                    .style
                    .as_ref()
                    .and_then(|s| s.custom_color.as_ref())
                    .and_then(|c| c.cursor)
                    .or_else(|| match &layer.content {
                        LayerContent::Composition(scene) => input(&scene.layers),
                        _ => None,
                    })
            })
        }
        let sample = |project: &Project, time| {
            input(&build_scene(project, time, 1.0, &mut SceneCache::new(), any_frame).layers)
                .unwrap()
        };
        assert_eq!(
            sample(&p, Time::from_millis(500)),
            RecordedCursor {
                position: [0.75, 0.25],
                available: true
            }
        );
        // Existing source-track behavior holds its final recorded position.
        assert_eq!(
            sample(&p, Time::from_millis(1750)),
            RecordedCursor {
                position: [1.0, 1.0],
                available: true
            }
        );
        let mut missing = p.clone();
        missing.media[0].cursor = None;
        assert_eq!(
            sample(&missing, Time::from_millis(500)),
            RecordedCursor::default()
        );
        let mut origin = p.clone();
        clip_mut(&mut origin, id).source_in = Time::ZERO;
        assert_eq!(
            sample(&origin, Time::ZERO),
            RecordedCursor {
                position: [0.0, 0.0],
                available: true
            }
        );
        let group = p.timeline.group_clips(&[id]).unwrap();
        let wrapper = clip_mut(&mut p, group);
        wrapper.start = Time::from_millis(3000);
        wrapper.source_in = Time::from_millis(250);
        wrapper.duration = Time::from_millis(1000);
        p.timeline.validate().unwrap();
        assert_eq!(
            sample(&p, Time::from_millis(3250)),
            RecordedCursor {
                position: [0.75, 0.25],
                available: true
            }
        );
    }
}
