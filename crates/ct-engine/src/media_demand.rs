//! Native media detail needed by visible camera-magnified quads. No decoding here.

use ct_model::{ClipId, ClipSource, Project, Time};
use ct_render::{Affine2, Projective2};
use std::collections::HashMap;

/// A decoder may retain several frames; bound both dimensions and RGBA footprint.
pub const MAX_EDGE: u32 = 8192;
pub const MAX_PIXELS: u64 = 16 * 1024 * 1024;

/// Resolution overrides for active camera branches only. Projects without a
/// magnifying camera retain the caller's existing decode and cache policy.
pub fn for_project(
    project: &Project,
    time: Time,
    output_scale: [f32; 2],
    legacy_limit: (u32, u32),
    gpu_limit: u32,
) -> HashMap<ClipId, (u32, u32)> {
    let mut demand = Demand {
        scopes: crate::nested::Scopes::new(project),
        sizes: HashMap::new(),
        legacy: legacy_limit,
        limit: gpu_limit.clamp(1, MAX_EDGE),
    };
    if !crate::camera::has_camera(&project.timeline) {
        return demand.sizes;
    }
    let matrix = Projective2::affine(Affine2 {
        a: output_scale[0],
        b: 0.0,
        c: 0.0,
        d: output_scale[1],
        tx: 0.0,
        ty: 0.0,
    });
    demand.visit(project, time, &[], matrix, false);
    demand.sizes
}

struct Demand {
    scopes: crate::nested::Scopes,
    sizes: HashMap<ClipId, (u32, u32)>,
    legacy: (u32, u32),
    limit: u32,
}

impl Demand {
    fn visit(
        &mut self,
        project: &Project,
        time: Time,
        path: &[ClipId],
        parent: Projective2,
        magnified: bool,
    ) {
        for (track, clip) in crate::mattes::required_clips(project, time) {
            let Some(placement) = crate::composition::placement(project, clip, track, time) else {
                continue;
            };
            if placement.opacity <= 0.0 {
                continue;
            }
            let camera = crate::camera::for_track(project, track, time);
            let magnified = magnified || camera.scale > 1.0;
            let mut owner = parent.then(Projective2::affine(Affine2 {
                a: camera.scale,
                b: 0.0,
                c: 0.0,
                d: camera.scale,
                tx: camera.offset[0],
                ty: camera.offset[1],
            }));
            if let Some(transition) =
                crate::composition::transition_effect(&project.timeline.tracks[track], clip, time)
                    .picture
            {
                let frame = transition.frame();
                if frame.opacity <= 0.0 {
                    continue;
                }
                if let Some(quad) = frame.quad {
                    let [w, h] = project.settings.canvas.map(|n| n.max(1) as f32);
                    if let Some(warp) = Projective2::quad(quad.map(|[x, y]| [x * w, y * h])) {
                        owner = owner.then(warp).then(Projective2::affine(Affine2 {
                            a: 1.0 / w,
                            b: 0.0,
                            c: 0.0,
                            d: 1.0 / h,
                            tx: 0.0,
                            ty: 0.0,
                        }));
                    }
                }
            }
            if let Some(pin) = &clip.transform.corner_pin
                && let Some(warp) = crate::composition::corner_warp(
                    placement.full_transform,
                    pin.at(time - clip.start),
                )
            {
                owner = owner.then(warp);
            }
            let quad = owner.then(Projective2::affine(placement.transform));
            let [u0, v0, u1, v1] = placement.uv;
            let (du, dv) = ((u1 - u0).max(1e-6), (v1 - v0).max(1e-6));
            match &clip.source {
                ClipSource::Group(group) => {
                    let child = crate::nested::child_project(project, group);
                    let [w, h] = child.settings.canvas.map(|n| n.max(1) as f32);
                    let mapping = quad.then(Projective2::affine(Affine2 {
                        a: 1.0 / (w * du),
                        b: 0.0,
                        c: 0.0,
                        d: 1.0 / (h * dv),
                        tx: -u0 / du,
                        ty: -v0 / dv,
                    }));
                    let mut child_path = path.to_vec();
                    child_path.push(clip.id);
                    self.visit(
                        &child,
                        crate::composition::source_time(project, clip, time),
                        &child_path,
                        mapping,
                        magnified,
                    );
                }
                ClipSource::Media {
                    video_stream: Some(stream),
                    media,
                    ..
                } if magnified => {
                    let Some(video) = project
                        .media(*media)
                        .and_then(|item| item.info.video_stream(*stream))
                    else {
                        continue;
                    };
                    let density = density(quad);
                    let needed = [density[0] / f64::from(du), density[1] / f64::from(dv)];
                    if let Some(size) =
                        limited([video.width, video.height], needed, self.legacy, self.limit)
                    {
                        self.sizes.insert(self.scopes.clip(path, clip.id), size);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Bound the homography's first derivatives over its whole visible unit quad.
/// Numerators are linear in the other axis; the denominator's minimum is at a
/// corner. This conservatively covers perspective stretch between sampled edges.
fn density(transform: Projective2) -> [f64; 2] {
    let m = transform.0.map(|row| row.map(f64::from));
    let denominators = [
        m[2][2],
        m[2][2] + m[2][0],
        m[2][2] + m[2][1],
        m[2].into_iter().sum(),
    ];
    if !denominators.iter().all(|n| n.is_finite())
        || !(denominators.iter().all(|n| *n > 1e-9) || denominators.iter().all(|n| *n < -1e-9))
    {
        return [f64::INFINITY; 2];
    }
    let denominator = denominators
        .into_iter()
        .map(f64::abs)
        .fold(f64::INFINITY, f64::min)
        .powi(2);
    std::array::from_fn(|axis| {
        [0.0, 1.0]
            .into_iter()
            .map(|other| {
                let uv = if axis == 0 {
                    [0.0, other]
                } else {
                    [other, 0.0]
                };
                let w = m[2][0] * uv[0] + m[2][1] * uv[1] + m[2][2];
                let derivative: [f64; 2] = std::array::from_fn(|row| {
                    let numerator = m[row][0] * uv[0] + m[row][1] * uv[1] + m[row][2];
                    m[row][axis] * w - m[2][axis] * numerator
                });
                derivative[0].hypot(derivative[1]) / denominator
            })
            .fold(0.0, f64::max)
    })
}

fn limited(
    native: [u32; 2],
    needed: [f64; 2],
    legacy: (u32, u32),
    limit: u32,
) -> Option<(u32, u32)> {
    if native.contains(&0) {
        return None;
    }
    let [w, h] = native.map(f64::from);
    let base = (f64::from(legacy.0) / w)
        .min(f64::from(legacy.1) / h)
        .min(1.0);
    let requested = (needed[0] / w).max(needed[1] / h).max(base).min(1.0);
    let quantized = 2.0_f64
        .powf((requested.max(1e-9).log2() * 4.0).ceil() / 4.0)
        .min(1.0);
    let cap = (f64::from(limit) / w.max(h))
        .min((MAX_PIXELS as f64 / (w * h)).sqrt())
        .min(1.0);
    let scale = quantized.min(cap);
    if requested <= base && base <= cap {
        return None;
    }
    // Flooring after the density round-up keeps the hard pixel/edge caps strict.
    Some((
        (w * scale).floor().max(1.0) as u32,
        (h * scale).floor().max(1.0) as u32,
    ))
}

/// Media mattes fit the owning canvas before its camera and all ancestor scales.
/// The legacy 4096 limit is unchanged for ordinary scenes.
pub(crate) fn for_matte(
    native: [u32; 2],
    fitted: [f32; 2],
    scale: Option<f32>,
    gpu_limit: u32,
) -> (u32, u32) {
    let limit = gpu_limit.clamp(1, MAX_EDGE);
    let legacy = (4096.min(limit), 4096.min(limit));
    scale
        .and_then(|scale| {
            limited(
                native,
                fitted.map(|side| f64::from(side * scale)),
                legacy,
                limit,
            )
        })
        .unwrap_or(legacy)
}
