//! Resolves track/media matte sources in the same scene path used by preview/export.

use crate::{motion_blur::DeferredExposure, scene_cache::MotionBlurSampleFailure};
use ct_media::{FrameAt, VideoDecoder};
use ct_model::{
    Clip, ClipId, Project, Time,
    matte::{MatteMode, MatteSource},
};
use ct_render::{Affine2, ImageData, Layer, LayerContent, LayerMatte, Scene};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

/// Includes hidden tracks used as matte sources, without changing selection visibility.
pub fn required_clips(project: &Project, t: Time) -> Vec<(usize, &Clip)> {
    required_on(&project.timeline, t)
}

pub(crate) fn required_on(timeline: &ct_model::Timeline, t: Time) -> Vec<(usize, &Clip)> {
    let mut clips = crate::composition::visible_on(timeline, t);
    let mut seen: HashSet<_> = clips.iter().map(|(_, c)| c.id).collect();
    let mut index = 0;
    while index < clips.len() {
        if let Some(matte) = clips[index].1.effects.matte
            && let MatteSource::Track(id) = matte.source
            && let Some((ti, track)) = timeline
                .tracks
                .iter()
                .enumerate()
                .find(|(_, tr)| tr.id == id)
        {
            let first = clips.len();
            for (ci, clip) in track.clips.iter().enumerate() {
                let (start, end) = crate::composition::visible_span(track, ci);
                if start <= t && t < end && clip.source.has_video() && seen.insert(clip.id) {
                    clips.push((ti, clip));
                }
            }
            // Hidden matte tracks keep the visible composition's transition order.
            if clips.len() - first == 2
                && clips[first]
                    .1
                    .transitions
                    .end
                    .is_some_and(|transition| transition.kind.outgoing_on_top())
            {
                clips.swap(first, first + 1);
            }
        }
        index += 1;
    }
    clips
}

#[derive(Default)]
pub struct MediaMatteCache {
    decoders: HashMap<MediaMatteKey, Option<MediaMatteEntry>>,
    used: HashSet<MediaMatteKey>,
    max_texture_dimension: Option<u32>,
}

// Keep only resolutions used by this scene. Fixed and following owners can share
// a source without repeatedly converting it to each other's size every UI frame.
type MediaMatteKey = (PathBuf, usize, (u32, u32));

struct MediaMatteEntry {
    decoder: VideoDecoder,
    image: Option<ImageData>,
    shown: Option<Time>,
}

impl MediaMatteCache {
    pub(crate) fn set_max_texture_dimension(&mut self, limit: u32) {
        self.max_texture_dimension = Some(limit);
    }

    fn layer(
        &mut self,
        project: &Project,
        clip: &Clip,
        id: ct_model::MediaId,
        time: Time,
        pixel_scale: Option<f32>,
    ) -> Option<Layer> {
        let item = project.media(id)?;
        let stream = item.info.video.first()?;
        let fitted =
            crate::composition::fitted_size(stream.display_size(), project.settings.canvas);
        let rotation = stream.rotation.rem_euclid(360);
        let size = if rotation == 90 || rotation == 270 {
            [fitted[1], fitted[0]]
        } else {
            fitted
        };
        let max_size = crate::media_demand::for_matte(
            [stream.width, stream.height],
            size,
            pixel_scale,
            self.max_texture_dimension
                .unwrap_or(crate::media_demand::MAX_EDGE),
        );
        let key = (item.path.clone(), stream.index, max_size);
        self.used.insert(key.clone());
        let entry = self
            .decoders
            .entry(key)
            .or_insert_with(|| {
                let mut decoder = VideoDecoder::open(&item.path, Some(stream.index)).ok()?;
                decoder.set_max_output_size(Some(max_size));
                decoder.set_premultiplied(true);
                Some(MediaMatteEntry {
                    decoder,
                    image: None,
                    shown: None,
                })
            })
            .as_mut()?;
        let time = clip
            .source_time(time)
            .max(Time::ZERO)
            .min((item.info.duration - Time::from_millis(1)).max(Time::ZERO));
        if let FrameAt::New(frame) = entry.decoder.frame_at_or_same(time, entry.shown).ok()?? {
            entry.shown = Some(frame.pts);
            entry.image = Some(ImageData {
                key: entry
                    .image
                    .as_ref()
                    .map_or_else(|| (1 << 54) | ImageData::next_serial(), |image| image.key),
                serial: ImageData::next_serial(),
                width: frame.width,
                height: frame.height,
                rgba: Arc::new(frame.rgba),
            });
        }
        let image = entry.image.clone()?;
        Some(Layer::new(
            LayerContent::PremultipliedImage(image),
            Affine2::rect(
                project.settings.canvas.map(|v| v as f32 / 2.0),
                size,
                rotation as f32,
            ),
        ))
    }
}

pub(crate) fn assemble(
    project: &Project,
    time: Time,
    groups: &[(usize, ClipId, Vec<Layer>)],
    media: &mut MediaMatteCache,
    bypass_camera: bool,
    pixel_scale: Option<f32>,
) -> Vec<Layer> {
    media.used.clear();
    let mut out = Vec::new();
    for (track, id, _) in groups {
        if !project.timeline.tracks[*track].hidden {
            out.extend(resolve(
                project,
                time,
                *id,
                groups,
                media,
                &mut Vec::new(),
                (false, bypass_camera, pixel_scale),
            ));
        }
    }
    media.decoders.retain(|key, _| media.used.contains(key));
    out
}

pub(crate) struct Assembly {
    pub(crate) layers: Vec<Layer>,
    pub(crate) errors: Vec<(ClipId, MotionBlurSampleFailure)>,
}

pub(crate) fn assemble_with_exposure(
    project: &Project,
    time: Time,
    groups: &[(usize, ClipId, Vec<Layer>)],
    media: &mut MediaMatteCache,
    bypass_camera: bool,
    pixel_scale: Option<f32>,
    deferred: &HashMap<ClipId, DeferredExposure>,
) -> Assembly {
    if deferred.is_empty() {
        return Assembly {
            layers: assemble(project, time, groups, media, bypass_camera, pixel_scale),
            errors: Vec::new(),
        };
    }
    media.used.clear();
    let mut assembly = Assembly {
        layers: Vec::new(),
        errors: Vec::new(),
    };
    for (track, id, _) in groups {
        if !project.timeline.tracks[*track].hidden {
            assembly.layers.extend(resolve_with_exposure(
                project,
                time,
                *id,
                groups,
                media,
                &mut Vec::new(),
                ResolveFlags {
                    as_source: false,
                    bypass_camera,
                    pixel_scale,
                    deferred: Some(deferred),
                    errors: &mut assembly.errors,
                },
            ));
        }
    }
    media.decoders.retain(|key, _| media.used.contains(key));
    assembly
}

struct ResolveFlags<'a> {
    as_source: bool,
    bypass_camera: bool,
    pixel_scale: Option<f32>,
    deferred: Option<&'a HashMap<ClipId, DeferredExposure>>,
    errors: &'a mut Vec<(ClipId, MotionBlurSampleFailure)>,
}

fn resolve(
    project: &Project,
    time: Time,
    id: ClipId,
    groups: &[(usize, ClipId, Vec<Layer>)],
    media: &mut MediaMatteCache,
    visited: &mut Vec<ClipId>,
    flags: (bool, bool, Option<f32>),
) -> Vec<Layer> {
    let (as_source, bypass_camera, pixel_scale) = flags;
    resolve_with_exposure(
        project,
        time,
        id,
        groups,
        media,
        visited,
        ResolveFlags {
            as_source,
            bypass_camera,
            pixel_scale,
            deferred: None,
            errors: &mut Vec::new(),
        },
    )
}

fn resolve_with_exposure(
    project: &Project,
    time: Time,
    id: ClipId,
    groups: &[(usize, ClipId, Vec<Layer>)],
    media: &mut MediaMatteCache,
    visited: &mut Vec<ClipId>,
    flags: ResolveFlags<'_>,
) -> Vec<Layer> {
    let ResolveFlags {
        as_source,
        bypass_camera,
        pixel_scale,
        deferred,
        errors,
    } = flags;
    if visited.contains(&id) {
        return Vec::new();
    }
    let Some((own_track, _, layers)) = groups.iter().find(|(_, cid, _)| *cid == id) else {
        return Vec::new();
    };
    let Some(clip) = project.timeline.clip(id) else {
        return Vec::new();
    };
    let camera = if bypass_camera {
        crate::camera::CameraMap::IDENTITY
    } else {
        crate::camera::for_track(project, *own_track, time)
    };
    let region = matches!(&clip.source,ct_model::ClipSource::Annotation(annotation) if matches!(annotation.kind,ct_model::annotation::AnnotationKind::Effect(_)));
    let transition =
        crate::composition::transition_effect(&project.timeline.tracks[*own_track], clip, time)
            .picture
            .filter(|transition| transition.frame() != Default::default());
    let finish = |layers, errors: &mut Vec<(ClipId, MotionBlurSampleFailure)>| {
        let mut layers = match transition {
            Some(transition) => {
                crate::transitions::apply(layers, project.settings.canvas, transition)
            }
            None => layers,
        };
        if !layers.is_empty()
            && let Some(exposure) = deferred.and_then(|deferred| deferred.get(&id))
        {
            let Some(layer) =
                exposure
                    .sampling
                    .picture(layers, exposure.raster_scale, exposure.texture_limit)
            else {
                errors.push((id, MotionBlurSampleFailure::InvalidTransform));
                return Vec::new();
            };
            layers = vec![layer];
        }
        camera.map_layers(&mut layers);
        layers
    };
    if clip.effects.matte.is_none()
        && (!region
            || (!as_source && transition.is_none() && camera == crate::camera::CameraMap::IDENTITY))
    {
        return finish(layers.clone(), errors);
    }
    visited.push(id);
    let canvas = project.settings.canvas;
    let backdrop = region.then(|| Scene {
        size: canvas,
        background: project
            .settings
            .background
            .map(|value| value as f32 / 255.0),
        layers: groups
            .iter()
            .filter(|(track, _, _)| track < own_track && !project.timeline.tracks[*track].hidden)
            .flat_map(|(_, source, _)| {
                let mut source = resolve_with_exposure(
                    project,
                    time,
                    *source,
                    groups,
                    media,
                    visited,
                    ResolveFlags {
                        as_source: false,
                        bypass_camera,
                        pixel_scale,
                        deferred,
                        errors: &mut *errors,
                    },
                );
                // Resolved sources are in output coordinates. Effects and mattes
                // are evaluated in their owner's coordinates before its camera.
                camera.inverse().map_layers(&mut source);
                source
            })
            .collect(),
    });
    let source = match clip.effects.matte.map(|matte| matte.source) {
        None => Vec::new(),
        Some(MatteSource::Track(track)) => groups
            .iter()
            .filter(|(ti, _, _)| project.timeline.tracks[*ti].id == track)
            .flat_map(|(_, source, _)| {
                let mut source = resolve_with_exposure(
                    project,
                    time,
                    *source,
                    groups,
                    media,
                    visited,
                    ResolveFlags {
                        as_source: true,
                        bypass_camera,
                        pixel_scale,
                        deferred,
                        errors: &mut *errors,
                    },
                );
                camera.inverse().map_layers(&mut source);
                source
            })
            .collect(),
        Some(MatteSource::Media(id)) => media
            .layer(
                project,
                clip,
                id,
                time,
                pixel_scale.map(|scale| scale * camera.scale),
            )
            .into_iter()
            .collect(),
    };
    visited.pop();
    let mode = match clip
        .effects
        .matte
        .map_or(MatteMode::Alpha, |matte| matte.mode)
    {
        MatteMode::Alpha => ct_render::MatteMode::Alpha,
        MatteMode::AlphaInverted => ct_render::MatteMode::AlphaInverted,
        MatteMode::Luma => ct_render::MatteMode::Luma,
        MatteMode::LumaInverted => ct_render::MatteMode::LumaInverted,
    };
    let mut picture = backdrop.clone().unwrap_or_else(|| Scene {
        size: canvas,
        background: [0.0; 4],
        layers: Vec::new(),
    });
    picture.layers.extend(layers.clone());
    let mut layer = Layer::new(
        LayerContent::Composition(Box::new(picture)),
        Affine2::rect(
            canvas.map(|v| v as f32 / 2.0),
            canvas.map(|v| v as f32),
            0.0,
        ),
    );
    if clip.effects.matte.is_some() {
        layer.matte = Some(Box::new(LayerMatte {
            layers: source,
            mode,
            backdrop: backdrop.map(Box::new),
        }));
    } else {
        layer.replace = region;
    }
    if region && transition.is_some() {
        // A region effect samples lower tracks. Keep that sample only inside its
        // affected region before moving the picture; lower tracks themselves stay put.
        let masks: Vec<_> = layers
            .iter()
            .filter_map(|original| {
                let LayerContent::Effect(effect) = original.content else {
                    return None;
                };
                if matches!(effect.kind, ct_render::EffectKind::Spotlight { .. }) {
                    return Some(Layer::new(LayerContent::Solid([1.0; 4]), layer.transform));
                }
                let mut mask = Layer::new(LayerContent::Solid([1.0; 4]), original.transform);
                mask.perspective = original.perspective;
                mask.style = Some(Box::new(ct_render::LayerStyle {
                    mask: Some(ct_render::MaskStyle {
                        ellipse: effect.ellipse,
                        rect: Layer::FULL_UV,
                        radius: 0.0,
                        // The sampled picture already contains the region feather.
                        // Restrict only its support here, without applying it twice.
                        feather: 0.0,
                        invert: false,
                    }),
                    ..Default::default()
                }));
                Some(mask)
            })
            .collect();
        let mut restricted = Layer::new(
            LayerContent::Composition(Box::new(Scene {
                size: canvas,
                background: [0.0; 4],
                layers: vec![layer],
            })),
            Affine2::rect(
                canvas.map(|v| v as f32 / 2.0),
                canvas.map(|v| v as f32),
                0.0,
            ),
        );
        restricted.matte = Some(Box::new(LayerMatte {
            layers: masks,
            mode: ct_render::MatteMode::Alpha,
            backdrop: None,
        }));
        finish(vec![restricted], errors)
    } else {
        finish(vec![layer], errors)
    }
}

#[cfg(test)]
#[path = "mattes/deferred_exposure_tests.rs"]
mod deferred_exposure_tests;
