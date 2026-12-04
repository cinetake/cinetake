//! One center-time picture with a bounded exposure of its own spatial transform.
use crate::scene_cache::MotionBlurSampleFailure;
use ct_model::{Clip, Project, Time, transition::TransitionKind};
use ct_render::{Affine2, Exposure, ExposureTransform, Layer, LayerContent, Projective2, Scene};

const MAX_EDGE: f32 = 4096.0;

pub(crate) struct Sampling {
    transforms: [Projective2; 9],
    pub max_scale: f32,
    center_rotation: f32,
    pub camera_motion: bool,
    /// The ordinary own-posed picture is exposed only after its center post effect.
    pub defer_picture: bool,
}

/// One qualified center picture to finish after ordinary transition/matte work.
pub(crate) struct DeferredExposure {
    pub(crate) sampling: Sampling,
    pub(crate) raster_scale: f32,
    pub(crate) texture_limit: u32,
}

/// No temporal content lookup occurs here. Non-spatial animation is read only by
/// the ordinary placement at center time. A static/zero exposure keeps that path.
pub(crate) fn sampling(
    project: &Project,
    clip: &Clip,
    track: usize,
    time: Time,
    center_projection: crate::camera::CameraMap,
    camera_enabled: bool,
) -> Result<Option<Sampling>, MotionBlurSampleFailure> {
    let Some(blur) = clip.effects.motion_blur else {
        return Ok(None);
    };
    let Some(times) = blur.sample_times(time, clip.start, clip.duration) else {
        return Ok(None);
    };
    if blur.include_camera && blur.exposure == Time::ZERO {
        return Ok(None);
    }
    let center = clip.transform.evaluated(time - clip.start);
    let poses = times.map(|sample| clip.transform.evaluated(sample - clip.start));
    let cameras = if blur.include_camera && camera_enabled {
        crate::camera::exposure_maps(project, track, &times)
            .ok_or(MotionBlurSampleFailure::InvalidCamera)?
    } else {
        [crate::camera::CameraMap::IDENTITY; 9]
    };
    let center_camera = cameras[4];
    if blur.include_camera && camera_enabled && center_camera != center_projection {
        return Err(MotionBlurSampleFailure::InvalidCamera);
    }
    let moving_camera = cameras.iter().any(|map| *map != center_camera);
    let static_own = poses.iter().all(|pose| {
        pose.position == center.position
            && pose.scale == center.scale
            && pose.rotation == center.rotation
    });
    if !moving_camera && static_own {
        return Ok(None);
    }
    let transition =
        super::composition::transition_effect(&project.timeline.tracks[track], clip, time);
    // Blur and Iris operate on the complete center-posed picture. Defer
    // exposure until the post effect has produced that canvas-aligned picture,
    // so the owning camera also moves the center Iris mask.
    if moving_camera
        && let Some(picture) = transition
            .picture
            .filter(|picture| picture.frame() != Default::default())
    {
        if !static_own || !matches!(picture.kind, TransitionKind::Blur | TransitionKind::Iris) {
            return Err(MotionBlurSampleFailure::UnsupportedPictureTransition);
        }
        if !center.scale.is_finite()
            || !center.rotation.is_finite()
            || center.position.iter().any(|value| !value.is_finite())
        {
            return Err(MotionBlurSampleFailure::InvalidTransform);
        }
        return deferred_camera(cameras, center_camera, center.rotation).map(Some);
    }
    let canvas = project.settings.canvas.map(|value| value as f32);
    let pivot = [
        canvas[0] * (0.5 + transition.offset[0]),
        canvas[1] * (0.5 + transition.offset[1]),
    ];
    let max_scale = poses
        .iter()
        .zip(cameras)
        .map(|(pose, camera)| {
            // raster_scale already includes the center camera. The source must meet
            // the greatest paired sample zoom, not only the center or own transform.
            pose.scale.max(0.0)
                * if moving_camera {
                    camera.scale / center_camera.scale
                } else {
                    1.0
                }
        })
        .fold(0.0_f32, f32::max);
    let mut transforms = poses.map(|pose| {
        let (sin, cos) = pose.rotation.to_radians().sin_cos();
        let scale = pose.scale.max(0.0);
        let (a, b, c, d) = (cos * scale, sin * scale, -sin * scale, cos * scale);
        Projective2::affine(Affine2 {
            a,
            b,
            c,
            d,
            tx: pivot[0] + pose.position[0] - a * pivot[0] - c * pivot[1],
            ty: pivot[1] + pose.position[1] - b * pivot[0] - d * pivot[1],
        })
    });
    if moving_camera {
        for (transform, camera) in transforms.iter_mut().zip(cameras) {
            // mattes::resolve later applies C(center) to the complete Exposure.
            // Its product with inv(C(center))*C(sample)*Own(sample) is exactly
            // C(sample)*Own(sample). Camera transforms are positive uniform maps.
            let ratio = f64::from(camera.scale) / f64::from(center_camera.scale);
            let offset = std::array::from_fn::<_, 2, _>(|axis| {
                (f64::from(camera.offset[axis]) - f64::from(center_camera.offset[axis]))
                    / f64::from(center_camera.scale)
            });
            for (axis, translation) in offset.into_iter().enumerate() {
                for column in 0..3 {
                    transform.0[axis][column] = (ratio * f64::from(transform.0[axis][column])
                        + if column == 2 { translation } else { 0.0 })
                        as f32;
                }
            }
        }
        if !max_scale.is_finite()
            || transforms
                .iter()
                .flat_map(|map| map.0.iter().flatten())
                .any(|v| !v.is_finite())
        {
            return Err(MotionBlurSampleFailure::InvalidTransform);
        }
    }
    Ok(Some(Sampling {
        transforms,
        max_scale,
        center_rotation: center.rotation,
        camera_motion: moving_camera,
        defer_picture: false,
    }))
}

/// Own pose/styles/matte/post effect are already baked into this picture.
/// The final ordinary C(center) therefore needs inv(C(center))*C(sample) only.
fn deferred_camera(
    cameras: [crate::camera::CameraMap; 9],
    center: crate::camera::CameraMap,
    center_rotation: f32,
) -> Result<Sampling, MotionBlurSampleFailure> {
    let (transforms, max_scale) =
        camera_ratios(cameras, center).ok_or(MotionBlurSampleFailure::InvalidTransform)?;
    Ok(Sampling {
        transforms,
        max_scale,
        center_rotation,
        camera_motion: true,
        defer_picture: true,
    })
}

/// Canvas maps inv(C(center))*C(sample) and their greatest zoom ratio. The ordinary
/// center camera is applied to the finished exposure later.
fn camera_ratios(
    cameras: [crate::camera::CameraMap; 9],
    center: crate::camera::CameraMap,
) -> Option<([Projective2; 9], f32)> {
    let max_scale = cameras
        .iter()
        .map(|camera| camera.scale / center.scale)
        .fold(0.0_f32, f32::max);
    let transforms = cameras.map(|camera| {
        let ratio = f64::from(camera.scale) / f64::from(center.scale);
        let offset = camera.offset.map(f64::from);
        Projective2::affine(Affine2 {
            a: ratio as f32,
            b: 0.0,
            c: 0.0,
            d: ratio as f32,
            tx: ((offset[0] - f64::from(center.offset[0])) / f64::from(center.scale)) as f32,
            ty: ((offset[1] - f64::from(center.offset[1])) / f64::from(center.scale)) as f32,
        })
    });
    if !max_scale.is_finite()
        || transforms
            .iter()
            .flat_map(|map| map.0.iter().flatten())
            .any(|value| !value.is_finite())
    {
        return None;
    }
    Some((transforms, max_scale))
}

/// Content-inclusive exposure: the clip's complete own picture is built at each of
/// the nine owner-clock sample times. Decoded media pictures remain the center
/// picture supplied by the frame callback; no source-video motion is estimated.
pub(crate) struct ContentSampling {
    pub times: [Time; 9],
    cameras: [Projective2; 9],
    /// Greatest sample camera zoom relative to the center camera (at least 1).
    pub max_scale: f32,
}

/// None keeps the ordinary picture: no content option, zero exposure, an inactive
/// center, or one repeated sample time without camera motion.
pub(crate) fn content_sampling(
    project: &Project,
    clip: &Clip,
    track: usize,
    time: Time,
    center_projection: crate::camera::CameraMap,
    camera_enabled: bool,
) -> Result<Option<ContentSampling>, MotionBlurSampleFailure> {
    let Some(blur) = clip.effects.motion_blur.filter(|blur| blur.include_content) else {
        return Ok(None);
    };
    if blur.exposure == Time::ZERO {
        return Ok(None);
    }
    let Some(times) = blur.sample_times(time, clip.start, clip.duration) else {
        return Ok(None);
    };
    let with_camera = blur.include_camera && camera_enabled;
    let cameras = if with_camera {
        crate::camera::exposure_maps(project, track, &times)
            .ok_or(MotionBlurSampleFailure::InvalidCamera)?
    } else {
        [crate::camera::CameraMap::IDENTITY; 9]
    };
    let center_camera = cameras[4];
    if with_camera && center_camera != center_projection {
        return Err(MotionBlurSampleFailure::InvalidCamera);
    }
    let moving_camera = cameras.iter().any(|map| *map != center_camera);
    if !moving_camera && times.iter().all(|sample| *sample == times[4]) {
        return Ok(None);
    }
    if moving_camera
        && super::composition::transition_effect(&project.timeline.tracks[track], clip, time)
            .picture
            .is_some_and(|picture| picture.frame() != Default::default())
    {
        // A center-time post effect would stay fixed on screen while the camera
        // moves every sample picture. Refuse instead of showing that mismatch.
        return Err(MotionBlurSampleFailure::UnsupportedPictureTransition);
    }
    let (cameras, max_scale) =
        camera_ratios(cameras, center_camera).ok_or(MotionBlurSampleFailure::InvalidTransform)?;
    Ok(Some(ContentSampling {
        times,
        cameras,
        max_scale: max_scale.max(1.0),
    }))
}

impl ContentSampling {
    /// Nine canvas-space layer sets become nine equally sized pictures of their
    /// common bounds. An empty set is a transparent sample that keeps its 1/9 weight.
    pub fn picture(
        &self,
        samples: Vec<Vec<Layer>>,
        raster_scale: f32,
        texture_limit: u32,
    ) -> Option<Layer> {
        if samples.len() != 9 {
            return None;
        }
        let limit = MAX_EDGE.min(texture_limit.max(1) as f32);
        let mut union = Bounds::empty();
        for layers in samples.iter().filter(|layers| !layers.is_empty()) {
            let sample = bounds(layers)?;
            union.include([sample.0[0], sample.0[1]]);
            union.include([sample.0[2], sample.0[3]]);
        }
        let union = union.rounded()?;
        let source_size = bounded_size(union.extent(), self.max_scale * raster_scale, limit);
        let sources = samples
            .into_iter()
            .map(|mut layers| {
                remap_layers(&mut layers, union.origin(), union.extent(), source_size);
                Scene {
                    size: source_size,
                    background: [0.0; 4],
                    layers,
                }
            })
            .collect();
        let quad = Projective2::affine(union.rect());
        exposure_layer(sources, self.cameras.map(|camera| camera.then(quad)), limit)
    }
}

impl Sampling {
    /// Shadow offsets are canvas-axis settings on the center picture. Pull them
    /// back through the center rotation before sampling the complete own picture.
    pub fn center_styles(&self, layers: &mut [Layer]) {
        if self.defer_picture {
            return; // Ordinary own pose already establishes the canvas-axis style.
        }
        let (sin, cos) = (-self.center_rotation).to_radians().sin_cos();
        for layer in layers {
            if let Some(style) = &mut layer.style
                && let Some(shadow) = &mut style.shadow
            {
                let [x, y] = shadow.offset;
                shadow.offset = [cos * x - sin * y, sin * x + cos * y];
            }
        }
    }

    pub fn picture(
        &self,
        mut layers: Vec<Layer>,
        raster_scale: f32,
        texture_limit: u32,
    ) -> Option<Layer> {
        let limit = MAX_EDGE.min(texture_limit.max(1) as f32);
        let source_bounds = bounds(&layers)?;
        let source_size =
            bounded_size(source_bounds.extent(), self.max_scale * raster_scale, limit);
        // The source covers its complete input picture, including off-canvas
        // pixels. Sampling can bring them into view later in the exposure.
        remap_layers(
            &mut layers,
            source_bounds.origin(),
            source_bounds.extent(),
            source_size,
        );
        let source = Scene {
            size: source_size,
            background: [0.0; 4],
            layers,
        };
        let source_quad = Projective2::affine(source_bounds.rect());
        let quads = self.transforms.map(|transform| transform.then(source_quad));
        exposure_layer(vec![source], quads, limit)
    }
}

/// One output picture averaging `quads` (unit square to canvas) over one shared
/// center picture or nine per-sample pictures given in sample order.
fn exposure_layer(mut sources: Vec<Scene>, quads: [Projective2; 9], limit: f32) -> Option<Layer> {
    let mut output = Bounds::empty();
    for transform in quads {
        for [u, v] in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            // A zero-scale sample is a point and contributes transparent pixels;
            // it remains a member of the fixed nine-sample denominator.
            output.include(transform.apply([u, v])?);
        }
    }
    let output = output.rounded()?;
    let size = bounded_size(output.extent(), 1.0, limit);
    let to_output = exposure_remap(output.origin(), output.extent(), size);
    let transforms = quads.map(|quad| to_output.then(quad.into()));
    let source = match sources.len() {
        1 => sources.remove(0),
        9 => sources.remove(4),
        _ => return None,
    };
    Some(Layer::new(
        LayerContent::Exposure(Box::new(Exposure {
            source: Box::new(source),
            samples: sources,
            transforms,
            size,
            max_dimension: limit as u32,
        })),
        output.rect(),
    ))
}

#[derive(Clone, Copy)]
struct Bounds([f32; 4]);
impl Bounds {
    fn empty() -> Self {
        Self([
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ])
    }
    fn include(&mut self, [x, y]: [f32; 2]) {
        self.0[0] = self.0[0].min(x);
        self.0[1] = self.0[1].min(y);
        self.0[2] = self.0[2].max(x);
        self.0[3] = self.0[3].max(y);
    }
    fn rounded(self) -> Option<Self> {
        if self.0.iter().any(|value| !value.is_finite()) {
            return None;
        }
        Some(Self([
            self.0[0].floor(),
            self.0[1].floor(),
            self.0[2].ceil(),
            self.0[3].ceil(),
        ]))
    }
    fn origin(self) -> [f32; 2] {
        [self.0[0], self.0[1]]
    }
    fn extent(self) -> [f32; 2] {
        [
            (self.0[2] - self.0[0]).max(1.0),
            (self.0[3] - self.0[1]).max(1.0),
        ]
    }
    fn rect(self) -> Affine2 {
        let [width, height] = self.extent();
        Affine2::rect(
            [self.0[0] + width / 2.0, self.0[1] + height / 2.0],
            [width, height],
            0.0,
        )
    }
}

fn bounds(layers: &[Layer]) -> Option<Bounds> {
    let mut result = Bounds::empty();
    for layer in layers {
        let transform = layer
            .perspective
            .unwrap_or_else(|| Projective2::affine(layer.transform));
        let margin = layer.style.as_ref().map_or(2.0, |style| {
            let shadow = style.shadow.map_or(0.0, |shadow| {
                shadow.blur + shadow.offset[0].abs().max(shadow.offset[1].abs())
            });
            shadow
                .max(style.glow.map_or(0.0, |glow| glow.radius))
                .max(2.0)
        });
        for [u, v] in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            let [x, y] = transform.apply([u, v])?;
            result.include([x - margin, y - margin]);
            result.include([x + margin, y + margin]);
        }
    }
    result.rounded()
}

fn bounded_size(extent: [f32; 2], demand: f32, limit: f32) -> [u32; 2] {
    let scale = demand.max(0.0).min(limit / extent[0].max(extent[1]));
    extent.map(|value| (value * scale).ceil().clamp(1.0, limit) as u32)
}
fn remap(origin: [f32; 2], extent: [f32; 2], target: [u32; 2]) -> Projective2 {
    let sx = target[0] as f32 / extent[0];
    let sy = target[1] as f32 / extent[1];
    Projective2::affine(Affine2 {
        a: sx,
        b: 0.0,
        c: 0.0,
        d: sy,
        tx: -origin[0] * sx,
        ty: -origin[1] * sy,
    })
}
fn remap_layers(layers: &mut [Layer], origin: [f32; 2], extent: [f32; 2], target: [u32; 2]) {
    let sx = target[0] as f32 / extent[0];
    let sy = target[1] as f32 / extent[1];
    let mapping = remap(origin, extent, target);
    for layer in layers {
        if let Some(perspective) = layer.perspective {
            layer.perspective = Some(mapping.then(perspective));
        }
        layer.transform.a *= sx;
        layer.transform.c *= sx;
        layer.transform.tx = (layer.transform.tx - origin[0]) * sx;
        layer.transform.b *= sy;
        layer.transform.d *= sy;
        layer.transform.ty = (layer.transform.ty - origin[1]) * sy;
        layer.effect_origin = [
            (layer.effect_origin[0] - origin[0]) * sx,
            (layer.effect_origin[1] - origin[1]) * sy,
        ];
        if let Some(style) = &mut layer.style {
            style.scale(sx, sy);
        }
        if let LayerContent::Effect(effect) = &mut layer.content {
            let scale = (sx + sy) / 2.0;
            effect.feather *= scale;
            match &mut effect.kind {
                ct_render::EffectKind::Blur { radius } => *radius *= scale,
                ct_render::EffectKind::Pixelate { block } => *block *= scale,
                _ => {}
            }
        }
    }
}

/// Scale the output grid without changing the already-resolved sample geometry.
/// Source resolution follows the greatest sample magnification, never only center.
pub(crate) fn resize(exposure: &mut Exposure, target: [u32; 2]) {
    let sx = f64::from(target[0]) / f64::from(exposure.size[0].max(1));
    let sy = f64::from(target[1]) / f64::from(exposure.size[1].max(1));
    exposure.transforms = exposure
        .transforms
        .map(|transform| transform.scaled(sx, sy));
    exposure.size = target;
    let mut demand = 0.0_f64;
    for transform in exposure.transforms {
        let points =
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|point| transform.apply(point));
        if let [Some(a), Some(b), Some(c), Some(d)] = points {
            let width = (b[0] - a[0])
                .hypot(b[1] - a[1])
                .max((c[0] - d[0]).hypot(c[1] - d[1]));
            let height = (d[0] - a[0])
                .hypot(d[1] - a[1])
                .max((c[0] - b[0]).hypot(c[1] - b[1]));
            demand = demand
                .max(width / f64::from(exposure.source.size[0].max(1)))
                .max(height / f64::from(exposure.source.size[1].max(1)));
        }
    }
    let size = bounded_size(
        exposure.source.size.map(|v| v as f32),
        demand as f32,
        MAX_EDGE.min(exposure.max_dimension.max(1) as f32),
    );
    if size != exposure.source.size {
        for source in exposure.sources_mut() {
            crate::composition::scale_scene_geometry(source, size);
        }
    }
}

pub(crate) fn target_size(size: [u32; 2], sx: f32, sy: f32, limit: u32) -> [u32; 2] {
    bounded_size(
        [size[0] as f32 * sx, size[1] as f32 * sy],
        1.0,
        MAX_EDGE.min(limit.max(1) as f32),
    )
}

/// Only exposure boundaries need this pass when the scene has no camera. Existing
/// direct/Composition paths stay untouched. An exposure's source remains complete;
/// only its final averaged output is restricted to the owning viewport.
pub(crate) fn prepare(scene: &mut Scene) {
    prepare_layers(&mut scene.layers, scene.size);
}

fn prepare_layers(layers: &mut [Layer], viewport: [u32; 2]) {
    for layer in layers {
        prepare_layer(layer, viewport);
        if let LayerContent::Composition(inner) = &mut layer.content {
            prepare(inner);
        }
        if let Some(matte) = &mut layer.matte {
            prepare_layers(&mut matte.layers, viewport);
            if let Some(backdrop) = &mut matte.backdrop {
                prepare(backdrop);
            }
        }
    }
}

pub(crate) fn prepare_layer(layer: &mut Layer, viewport: [u32; 2]) {
    crop_output(layer, viewport);
    if let LayerContent::Exposure(exposure) = &mut layer.content {
        let sx = layer.transform.a.hypot(layer.transform.b) / exposure.size[0].max(1) as f32;
        let sy = layer.transform.c.hypot(layer.transform.d) / exposure.size[1].max(1) as f32;
        let target = target_size(exposure.size, sx, sy, exposure.max_dimension);
        resize(exposure, target);
        for source in exposure.sources_mut() {
            crate::camera::prepare_rasters(source);
        }
    }
}

fn crop_output(layer: &mut Layer, viewport: [u32; 2]) {
    // Engine-produced exposure quads are axis aligned; own rotation/pin is inside
    // the exposure. Do not reinterpret arbitrary public perspective/UV clipping.
    let transform = layer.transform;
    if layer.perspective.is_some()
        || layer.style.is_some()
        || layer.uv != Layer::FULL_UV
        || transform.b != 0.0
        || transform.c != 0.0
        || transform.a <= 0.0
        || transform.d <= 0.0
    {
        return;
    }
    let LayerContent::Exposure(exposure) = &mut layer.content else {
        return;
    };
    let origin = [
        transform.tx.max(-2.0).floor(),
        transform.ty.max(-2.0).floor(),
    ];
    let end = [
        (transform.tx + transform.a)
            .min(viewport[0] as f32 + 2.0)
            .ceil(),
        (transform.ty + transform.d)
            .min(viewport[1] as f32 + 2.0)
            .ceil(),
    ];
    if origin.iter().chain(&end).any(|value| !value.is_finite()) {
        return;
    }
    if end[0] <= origin[0] || end[1] <= origin[1] {
        // This final owner viewport cannot observe the exposure at all.
        exposure.source.layers.clear();
        exposure.source.background = [0.0; 4];
        exposure.source.size = [1; 2];
        exposure.samples.clear();
        exposure.size = [1; 2];
        exposure.transforms = [ExposureTransform([[0.0; 3]; 3]); 9];
        layer.transform = Affine2::rect([0.5; 2], [1.0; 2], 0.0);
        return;
    }
    let extent = [end[0] - origin[0], end[1] - origin[1]];
    let target = bounded_size(
        extent,
        1.0,
        MAX_EDGE.min(exposure.max_dimension.max(1) as f32),
    );
    let old_to_canvas = ExposureTransform([
        [
            f64::from(transform.a) / f64::from(exposure.size[0].max(1)),
            0.0,
            f64::from(transform.tx),
        ],
        [
            0.0,
            f64::from(transform.d) / f64::from(exposure.size[1].max(1)),
            f64::from(transform.ty),
        ],
        [0.0, 0.0, 1.0],
    ]);
    let mapping = exposure_remap(origin, extent, target).then(old_to_canvas);
    exposure.transforms = exposure.transforms.map(|sample| mapping.then(sample));
    exposure.size = target;
    layer.transform = Affine2::rect(
        [origin[0] + extent[0] / 2.0, origin[1] + extent[1] / 2.0],
        extent,
        0.0,
    );
}

// Keep normalization/cropping in CPU f64. A large offscreen union must not round
// a small visible sample to the same capped-grid coordinate as its neighbor.
fn exposure_remap(origin: [f32; 2], extent: [f32; 2], target: [u32; 2]) -> ExposureTransform {
    let sx = f64::from(target[0]) / f64::from(extent[0]);
    let sy = f64::from(target[1]) / f64::from(extent[1]);
    ExposureTransform([
        [sx, 0.0, -f64::from(origin[0]) * sx],
        [0.0, sy, -f64::from(origin[1]) * sy],
        [0.0, 0.0, 1.0],
    ])
}
