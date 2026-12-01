//! Shared logical-canvas to final-output mapping for composition cameras.
use ct_model::{Project, Time, camera::CameraView};
use ct_render::{Affine2, EffectKind, Layer, LayerContent, Projective2};

mod rasters;
mod viewport;
pub(crate) use rasters::prepare as prepare_rasters;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraMap {
    pub scale: f32,
    pub offset: [f32; 2],
}

impl Default for CameraMap {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl CameraMap {
    pub const IDENTITY: Self = Self {
        scale: 1.0,
        offset: [0.0; 2],
    };

    pub fn new(view: CameraView, canvas: [u32; 2]) -> Self {
        // Project validation rejects invalid persisted values. Directly constructed
        // projects still must not send NaNs or infinities to the GPU or hit testing.
        if view.validate().is_err() || canvas.contains(&0) {
            return Self::IDENTITY;
        }
        let scale = 1.0 / view.extent;
        Self {
            scale,
            offset: std::array::from_fn(|axis| {
                canvas[axis] as f32 * (0.5 - view.center[axis] * scale)
            }),
        }
    }

    pub fn apply(self, point: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| point[axis] * self.scale + self.offset[axis])
    }

    pub fn invert(self, point: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| (point[axis] - self.offset[axis]) / self.scale)
    }

    pub fn inverse(self) -> Self {
        Self {
            scale: 1.0 / self.scale,
            offset: self.offset.map(|value| -value / self.scale),
        }
    }

    pub fn map_affine(self, transform: Affine2) -> Affine2 {
        let [tx, ty] = self.apply([transform.tx, transform.ty]);
        Affine2 {
            a: transform.a * self.scale,
            b: transform.b * self.scale,
            c: transform.c * self.scale,
            d: transform.d * self.scale,
            tx,
            ty,
        }
    }

    pub(crate) fn map_layers(self, layers: &mut [Layer]) {
        if self == Self::IDENTITY {
            return;
        }
        for layer in layers {
            layer.transform = self.map_affine(layer.transform);
            layer.perspective = layer.perspective.map(|warp| {
                Projective2::affine(Affine2 {
                    a: self.scale,
                    b: 0.0,
                    c: 0.0,
                    d: self.scale,
                    tx: self.offset[0],
                    ty: self.offset[1],
                })
                .then(warp)
            });
            layer.effect_origin = self.apply(layer.effect_origin);
            if let Some(style) = &mut layer.style {
                style.scale(self.scale, self.scale);
            }
            if let LayerContent::Effect(effect) = &mut layer.content {
                effect.feather *= self.scale;
                match &mut effect.kind {
                    EffectKind::Blur { radius } => *radius *= self.scale,
                    EffectKind::Pixelate { block } => *block *= self.scale,
                    _ => {}
                }
            }
            if let Some(matte) = &mut layer.matte {
                self.map_layers(&mut matte.layers);
                if let Some(backdrop) = &mut matte.backdrop {
                    self.map_layers(&mut backdrop.layers);
                }
            }
            // A Composition's own coordinates stay local. Its outer quad moves;
            // the raster planner later chooses resolution from that final quad.
        }
    }
}

pub fn for_timeline(project: &Project, time: Time) -> CameraMap {
    project
        .timeline
        .camera
        .as_ref()
        .map_or(CameraMap::IDENTITY, |camera| {
            CameraMap::new(camera.at(time), project.settings.canvas)
        })
}

pub fn for_track(project: &Project, track: usize, time: Time) -> CameraMap {
    if project
        .timeline
        .tracks
        .get(track)
        .is_some_and(|track| track.camera_exempt)
    {
        CameraMap::IDENTITY
    } else {
        for_timeline(project, time)
    }
}

pub(crate) fn has_camera(timeline: &ct_model::Timeline) -> bool {
    timeline.camera.is_some() || timeline.tracks.iter().flat_map(|track| &track.clips).any(|clip| {
        matches!(&clip.source, ct_model::ClipSource::Group(group) if has_camera(&group.timeline))
    })
}

/// Checked read-only maps for one exposure's already-resolved owner-clock times.
/// Legacy CameraMap::new/for_track identity fallback is deliberately unchanged.
pub(crate) fn exposure_maps(
    project: &Project,
    track: usize,
    times: &[Time; 9],
) -> Option<[CameraMap; 9]> {
    let track = project.timeline.tracks.get(track)?;
    if track.camera_exempt || project.timeline.camera.is_none() {
        return Some([CameraMap::IDENTITY; 9]);
    }
    let camera = project.timeline.camera.as_ref()?;
    camera.validate().ok()?;
    if project.settings.canvas.contains(&0) {
        return None;
    }
    let maps = times.map(|time| CameraMap::new(camera.at(time), project.settings.canvas));
    maps.iter()
        .all(|map| {
            map.scale.is_finite() && map.scale > 0.0 && map.offset.iter().all(|v| v.is_finite())
        })
        .then_some(maps)
}
