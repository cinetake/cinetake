//! Per-layer effects of visual clips: chroma key, color adjustment, LUT, mask, rounded
//! corners, border and cursor spotlight in the layer's own fragment shader, plus the
//! drop shadow and glow that the compositor draws under the layer from its blurred
//! alpha.

use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};

use crate::{FORMAT, Layer, LayerContent};

/// Effects of one layer. Sizes are in target pixels; rectangles are in the layer's unit
/// square (the input space of [`Layer::transform`]), so they move with the layer.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerStyle {
    pub chroma_key: Option<ChromaKeyStyle>,
    /// Coverage from a mask picture of the same image (background removal).
    pub alpha_mask: Option<AlphaMaskStyle>,
    pub color: Option<ColorStyle>,
    pub lut: Option<LutStyle>,
    pub custom_color: Option<CustomColor>,
    /// Rectangle `[u0, v0, u1, v1]` whose edge gets the rounded corners and the border:
    /// the clip's own crop, so that a wipe cuts the layer without drawing a new edge.
    pub shape: [f32; 4],
    pub corner_radius: f32,
    pub mask: Option<MaskStyle>,
    pub border: Option<BorderStyle>,
    pub shadow: Option<ShadowStyle>,
    pub glow: Option<GlowStyle>,
    pub spotlight: Option<SpotlightStyle>,
    /// Rectangle `[u0, v0, u1, v1]` that the shadow and glow leave out: an opening in
    /// the layer (a device's screen) through which what is below shows unchanged.
    pub knockout: Option<[f32; 4]>,
    /// Draws only the shadow and glow, not the layer: it stands in for a layer with the
    /// same outline drawn later (a device whose screen it fills, so that the screen
    /// casts them too).
    pub underlay_only: bool,
}

impl Default for LayerStyle {
    fn default() -> Self {
        Self {
            chroma_key: None,
            alpha_mask: None,
            color: None,
            lut: None,
            custom_color: None,
            shape: [0.0, 0.0, 1.0, 1.0],
            corner_radius: 0.0,
            mask: None,
            border: None,
            shadow: None,
            glow: None,
            spotlight: None,
            knockout: None,
            underlay_only: false,
        }
    }
}

impl LayerStyle {
    /// Scales the pixel sizes for a target `sx`, `sy` times as large.
    pub fn scale(&mut self, sx: f32, sy: f32) {
        let s = (sx + sy) / 2.0;
        self.corner_radius *= s;
        if let Some(mask) = &mut self.mask {
            mask.radius *= s;
            mask.feather *= s;
        }
        if let Some(border) = &mut self.border {
            border.width *= s;
        }
        if let Some(shadow) = &mut self.shadow {
            shadow.offset[0] *= sx;
            shadow.offset[1] *= sy;
            shadow.blur *= s;
        }
        if let Some(glow) = &mut self.glow {
            glow.radius *= s;
        }
        if let Some(spotlight) = &mut self.spotlight {
            spotlight.feather *= s;
        }
    }

    /// Whether the compositor draws a shadow or glow under the layer.
    pub(crate) fn has_underlay(&self) -> bool {
        self.shadow.is_some_and(|s| s.color[3] > 0.0)
            || self
                .glow
                .is_some_and(|g| g.color[3] > 0.0 && g.intensity > 0.0)
    }
}

/// One admitted RGB expression. Parameters and progress are uniforms, not shader keys.
/// Finite parameters are bounded to -2..=2 and progress to 0..=1 by the renderer.
/// Nonfinite public inputs refuse this effect and use its non-custom fallback.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomColor {
    pub expression: Arc<str>,
    pub parameters: [f32; 4],
    pub progress: f32,
    /// None is the original ABI; Some opts into the recorded-cursor ABI,
    /// including when its per-frame availability is false.
    pub cursor: Option<crate::custom_color::RecordedCursor>,
}

/// The first custom effect that could not be rendered. The target still contains
/// the scene with a non-custom fallback for each failed effect.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct CustomColorError(pub String);

/// Removes a key color (straight RGB in 0..=1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChromaKeyStyle {
    pub color: [f32; 3],
    /// Chroma distance (0 = the key color, 1 = grey) up to which pixels are removed.
    pub tolerance: f32,
    /// Width of the soft transition beyond the tolerance.
    pub softness: f32,
    /// How much of the key color's tint is taken out of the remaining pixels (0..=1).
    pub despill: f32,
}

/// Brightness, contrast, saturation, temperature (each -1..=1, 0 = unchanged) and gamma
/// (1 = unchanged), applied in that order of [`ColorStyle::apply`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorStyle {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub gamma: f32,
}

impl ColorStyle {
    /// The adjusted color of straight `rgb` (0..=1). The shader does the same; this
    /// copy draws previews and serves as the tests' reference.
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let t = self.temperature;
        // Warmer: more red, a little more green, less blue.
        let warm = [1.0 + 0.3 * t, 1.0 + 0.05 * t, 1.0 - 0.3 * t];
        let mut c = [0.0; 3];
        for i in 0..3 {
            c[i] = (rgb[i] * warm[i] - 0.5) * (1.0 + self.contrast) + 0.5 + self.brightness;
        }
        let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let gamma = 1.0 / self.gamma.max(0.01);
        c.map(|v| {
            (luma + (v - luma) * (1.0 + self.saturation))
                .clamp(0.0, 1.0)
                .powf(gamma)
        })
    }
}

/// A 3D color lookup table: `size`³ RGBA8 entries, red varying fastest, then green,
/// then blue.
#[derive(Clone)]
pub struct LutData {
    /// Identifies the texture slot (e.g. a hash of the file path).
    pub key: u64,
    /// Changes whenever the entries change; equal serials skip the upload.
    pub serial: u64,
    pub size: u32,
    pub rgba: Arc<Vec<u8>>,
    /// Input range mapped onto the table.
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
}

impl std::fmt::Debug for LutData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LutData")
            .field("key", &self.key)
            .field("serial", &self.serial)
            .field("size", &self.size)
            .finish()
    }
}

impl PartialEq for LutData {
    fn eq(&self, other: &Self) -> bool {
        (self.key, self.serial, self.size) == (other.key, other.serial, other.size)
            && self.domain_min == other.domain_min
            && self.domain_max == other.domain_max
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LutStyle {
    pub lut: LutData,
    /// Mix between the original (0) and the graded color (1).
    pub strength: f32,
}

/// One coverage value per pixel (0 = transparent, 255 = opaque), rows top to bottom.
/// It spans the same picture as the layer's texture, so it is sampled at the layer's
/// texture coordinates (crop and rotation included) and may have another resolution.
#[derive(Clone)]
pub struct MaskData {
    /// Identifies the texture slot (e.g. the clip).
    pub key: u64,
    /// Changes whenever the values change; equal serials skip the upload.
    pub serial: u64,
    pub width: u32,
    pub height: u32,
    pub coverage: Arc<Vec<u8>>,
}

impl MaskData {
    /// Whether the size is positive and the values fill it.
    pub fn is_complete(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.coverage.len() >= self.width as usize * self.height as usize
    }
}

impl std::fmt::Debug for MaskData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MaskData")
            .field("key", &self.key)
            .field("serial", &self.serial)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

impl PartialEq for MaskData {
    fn eq(&self, other: &Self) -> bool {
        (self.key, self.serial, self.width, self.height)
            == (other.key, other.serial, other.width, other.height)
    }
}

/// Multiplies the layer's alpha by its mask's coverage, remapped so that mask values
/// at or below `low` hide the picture and values at or above `high` keep it.
#[derive(Debug, Clone, PartialEq)]
pub struct AlphaMaskStyle {
    pub mask: MaskData,
    pub low: f32,
    pub high: f32,
}

/// Shows only part of the layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaskStyle {
    pub ellipse: bool,
    /// Kept area `[u0, v0, u1, v1]` in the unit square (may reach beyond it).
    pub rect: [f32; 4],
    /// Corner radius of rectangles in pixels.
    pub radius: f32,
    /// Soft edge width in pixels.
    pub feather: f32,
    /// Keep the outside instead of the inside.
    pub invert: bool,
}

/// A line along the inside of the layer's visible shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderStyle {
    /// Straight RGBA.
    pub color: [f32; 4],
    pub width: f32,
}

/// The layer's visible alpha, blurred, moved and colored, under the layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowStyle {
    /// Straight RGBA; alpha is the shadow's opacity.
    pub color: [f32; 4],
    /// Offset in target pixels (x right, y down).
    pub offset: [f32; 2],
    /// Blur radius in target pixels (about three standard deviations).
    pub blur: f32,
}

/// A colored halo around the layer's visible shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlowStyle {
    /// Straight RGBA.
    pub color: [f32; 4],
    /// Reach in target pixels.
    pub radius: f32,
    /// 0..=2, 1 = normal.
    pub intensity: f32,
}

/// Darkens the layer's picture outside an ellipse (a spotlight on the recorded cursor).
/// Only the layer's own visible pixels darken, not what shows through where its other
/// effects make it transparent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpotlightStyle {
    /// Rectangle `[u0, v0, u1, v1]` of the lit ellipse in the unit square.
    pub rect: [f32; 4],
    /// Soft edge width inside the ellipse in pixels.
    pub feather: f32,
    /// How much the rest is darkened (0..=1).
    pub dim: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct StyleUniforms {
    tint: [f32; 4],
    params: [f32; 4],
    size: [f32; 4],
    shape: [f32; 4],
    border_color: [f32; 4],
    mask_rect: [f32; 4],
    mask: [f32; 4],
    soft_edges: [f32; 4],
    key_color: [f32; 4],
    key: [f32; 4],
    color: [f32; 4],
    color2: [f32; 4],
    lut_min: [f32; 4],
    lut_scale: [f32; 4],
    spotlight: [f32; 4],
    custom_parameters: [f32; 4],
}

impl StyleUniforms {
    /// The same block for the layer drawn at full opacity (the offscreen copy whose
    /// alpha makes the shadow and glow).
    pub fn opaque(mut self) -> Self {
        self.params[0] = 1.0;
        self
    }
}

fn flag(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

/// The style block of a layer (see `style.wgsl`).
pub(crate) fn uniforms(layer: &Layer, style: &LayerStyle) -> StyleUniforms {
    let t = &layer.transform;
    let tint = match &layer.content {
        LayerContent::Solid(c) => *c,
        _ => [1.0; 4],
    };
    let mut u = StyleUniforms {
        tint,
        params: [
            layer.opacity,
            style.corner_radius.max(0.0),
            style.border.map_or(0.0, |b| b.width.max(0.0)),
            style.spotlight.map_or(0.0, |s| s.dim.clamp(0.0, 1.0)),
        ],
        size: [t.a.hypot(t.b), t.c.hypot(t.d), 0.0, 0.0],
        shape: style.shape,
        lut_scale: [1.0; 4],
        ..Zeroable::zeroed()
    };
    if let Some(border) = style.border {
        u.border_color = border.color;
    }
    if let Some(mask) = style.mask {
        u.mask_rect = mask.rect;
        u.mask = [
            1.0,
            flag(mask.ellipse),
            flag(mask.invert),
            mask.radius.max(0.0),
        ];
        u.soft_edges[0] = mask.feather.max(0.0);
    }
    if let Some(spotlight) = style.spotlight {
        u.spotlight = spotlight.rect;
        u.soft_edges[1] = spotlight.feather.max(0.0);
    }
    if let Some(key) = style.chroma_key {
        u.key_color = [key.color[0], key.color[1], key.color[2], 1.0];
        u.key = [
            key.tolerance.max(0.0),
            key.softness.max(0.0),
            key.despill.clamp(0.0, 1.0),
            0.0,
        ];
    }
    if let Some(mask) = &style.alpha_mask {
        // Spare lanes keep the 256-byte style uniform ABI.
        let low = finite_bound(mask.low, -2.0, 2.0);
        let high = finite_bound(mask.high, -2.0, 2.0).max(low + 1e-4);
        u.key[3] = 1.0;
        u.lut_min[3] = low;
        u.lut_scale[3] = 1.0 / (high - low);
    }
    if let Some(c) = style.color {
        u.color = [c.brightness, c.contrast, c.saturation, c.temperature];
        u.color2 = [c.gamma.max(0.01), 1.0, 0.0, 0.0];
    }
    if let Some(lut) = &style.lut {
        u.size[2] = lut.lut.size as f32;
        u.size[3] = lut.strength.clamp(0.0, 1.0);
        let (lo, hi) = (lut.lut.domain_min, lut.lut.domain_max);
        for i in 0..3 {
            u.lut_min[i] = lo[i];
            u.lut_scale[i] = 1.0 / (hi[i] - lo[i]).max(1e-6);
        }
    }
    if let Some(custom) = &style.custom_color {
        // Invalid public values are rejected during pipeline preparation too. Keep
        // even unused uniform data finite when drawing the ordinary fallback.
        u.color2[2] = finite_bound(custom.progress, 0.0, 1.0);
        u.custom_parameters = custom.parameters.map(|v| finite_bound(v, -2.0, 2.0));
        if let Some(cursor) = custom.cursor.filter(|v| v.available) {
            // Reuse spare lanes, retaining the 256-byte style uniform ABI.
            u.soft_edges[2] = finite_bound(cursor.position[0], 0.0, 1.0);
            u.soft_edges[3] = finite_bound(cursor.position[1], 0.0, 1.0);
            u.color2[3] = 1.0;
        }
    }
    u
}

fn finite_bound(value: f32, minimum: f32, maximum: f32) -> f32 {
    if value.is_finite() {
        value.clamp(minimum, maximum)
    } else {
        0.0
    }
}

struct CachedLut {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    serial: u64,
    size: u32,
    last_used: u64,
}

struct CachedMask {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    serial: u64,
    last_used: u64,
}

/// Frames a LUT texture may stay unused before it is freed.
const EVICT_AFTER_FRAMES: u64 = 240;

/// Pipelines and LUT textures of styled layers, and the shadow and glow passes.
pub(crate) struct StyleRenderer {
    pipeline: wgpu::RenderPipeline,
    pipeline_layout: wgpu::PipelineLayout,
    // Exact source identity avoids collisions. Fixed ABI/format and device are
    // owned by this renderer. Negative entries remain until explicit reset.
    custom: HashMap<(Arc<str>, bool), Result<wgpu::RenderPipeline, CustomColorError>>,
    style_layout: wgpu::BindGroupLayout,
    lut_layout: wgpu::BindGroupLayout,
    /// The style uniform block (dynamic offset into the compositor's uniform buffer).
    style_group: wgpu::BindGroup,
    lut_sampler: wgpu::Sampler,
    /// Bound for layers without a LUT.
    identity: CachedLut,
    luts: HashMap<u64, CachedLut>,
    mask_layout: wgpu::BindGroupLayout,
    /// Bound for layers without a mask (full coverage).
    identity_mask: CachedMask,
    masks: HashMap<u64, CachedMask>,
    /// Clears a rectangle of an offscreen texture.
    pub clear: wgpu::RenderPipeline,
    /// Vertical blur of the layer's alpha, moved and colored.
    pub shadow: wgpu::RenderPipeline,
    /// Vertical blur of the layer's alpha as a halo.
    pub glow: wgpu::RenderPipeline,
}

// The ordinary module keeps only this comment, so its color operations stay
// identical. The custom variant replaces it with the fixed invocation below.
const CUSTOM_MARKER: &str = "// CT_CUSTOM_COLOR_STAGE";
const CUSTOM_INPUTS: &str = r#"
fn ct_custom_unit(value: f32) -> f32 {
    // NaN and infinity cannot become expression inputs, even when another public
    // style or transform is malformed. This is not shader-source admission.
    if ((bitcast<u32>(value) & 0x7f800000u) == 0x7f800000u) { return 0.0; }
    return clamp(value, 0.0, 1.0);
}
"#;
const CUSTOM_CALL: &str = r#"
    let custom_rgb = vec3f(ct_custom_unit(rgb.r), ct_custom_unit(rgb.g), ct_custom_unit(rgb.b));
    let custom_uv = vec2f(ct_custom_unit(in.unit.x), ct_custom_unit(in.unit.y));
    rgb = clamp(ct_custom_color(custom_rgb, custom_uv, style.color2.z, style.custom_parameters), vec3f(0.0), vec3f(1.0));
"#;

const CUSTOM_CURSOR_CALL: &str = r#"
    let custom_rgb = vec3f(ct_custom_unit(rgb.r), ct_custom_unit(rgb.g), ct_custom_unit(rgb.b));
    let custom_uv = vec2f(ct_custom_unit(in.unit.x), ct_custom_unit(in.unit.y));
    rgb = clamp(ct_custom_color(custom_rgb, custom_uv, style.color2.z, style.custom_parameters,
        style.soft_edges.zw, style.color2.w), vec3f(0.0), vec3f(1.0));
"#;

fn create_styled_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("styled layer"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_styled"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_styled"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl StyleRenderer {
    /// `effect_layout` binds one texture (for the clear pass), `underlay_layout` the
    /// blurred alpha and the offscreen layer (for the shadow and glow passes).
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layer_layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
        effect_shader: &wgpu::ShaderModule,
        effect_layout: &wgpu::BindGroupLayout,
        underlay_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("styled layer"),
            source: wgpu::ShaderSource::Wgsl(
                [include_str!("shader.wgsl"), include_str!("style.wgsl")]
                    .concat()
                    .into(),
            ),
        });
        let style_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("style"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<StyleUniforms>() as u64
                    ),
                },
                count: None,
            }],
        });
        let lut_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lut"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let mask_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("alpha mask"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("styled layer"),
            bind_group_layouts: &[
                Some(layer_layout),
                Some(&style_layout),
                Some(&lut_layout),
                Some(&mask_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = create_styled_pipeline(device, &pipeline_layout, &shader);
        let lut_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lut"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let identity_data = LutData {
            key: u64::MAX,
            serial: 1,
            size: 2,
            rgba: Arc::new(
                (0..8u32)
                    .flat_map(|i| [i & 1, (i >> 1) & 1, i >> 2, 1].map(|v| v as u8 * 255))
                    .collect(),
            ),
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
        };
        let identity =
            Self::create_lut(device, queue, &lut_layout, &lut_sampler, &identity_data, 0);
        let identity_mask = Self::create_mask(
            device,
            queue,
            &mask_layout,
            &lut_sampler,
            &MaskData {
                key: u64::MAX,
                serial: 1,
                width: 1,
                height: 1,
                coverage: Arc::new(vec![255]),
            },
            0,
        );
        let premultiplied = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let effect = |layout, entry, blend| {
            crate::compositor::create_pipeline(device, layout, effect_shader, entry, blend)
        };
        Self {
            pipeline,
            pipeline_layout,
            custom: HashMap::new(),
            style_group: Self::style_group(device, &style_layout, uniforms),
            style_layout,
            lut_layout,
            lut_sampler,
            identity,
            luts: HashMap::new(),
            mask_layout,
            identity_mask,
            masks: HashMap::new(),
            clear: effect(effect_layout, "fs_clear", None),
            shadow: effect(underlay_layout, "fs_shadow", premultiplied),
            glow: effect(underlay_layout, "fs_glow", premultiplied),
        }
    }

    /// Prepare once per exact expression; never evict/recompile a broken effect
    /// on every paint. A full cache refuses new expressions until an explicit reset.
    pub fn prepare_custom(
        &mut self,
        device: &wgpu::Device,
        custom: &CustomColor,
    ) -> Result<wgpu::RenderPipeline, CustomColorError> {
        if !custom.progress.is_finite() || custom.parameters.iter().any(|v| !v.is_finite()) {
            return Err(CustomColorError(
                "custom color uniforms must be finite".into(),
            ));
        }
        // Bound the cache key before taking ownership of arbitrary public input.
        if custom.expression.len() > 2048 {
            return Err(CustomColorError(
                "custom color expression exceeds 2048 bytes".into(),
            ));
        }
        if custom.cursor.is_some_and(|c| {
            c.position
                .iter()
                .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        }) {
            return Err(CustomColorError(
                "custom cursor coordinates must be finite and normalized".into(),
            ));
        }
        let key = (custom.expression.clone(), custom.cursor.is_some());
        if let Some(cached) = self.custom.get(&key) {
            return cached.clone();
        }
        if self.custom.len() >= 32 {
            return Err(CustomColorError(
                "custom color cache is full; explicitly retry to reset it".into(),
            ));
        }
        let result = self.compile_custom(device, &custom.expression, custom.cursor.is_some());
        self.custom.insert(key, result.clone());
        result
    }

    fn compile_custom(
        &self,
        device: &wgpu::Device,
        expression: &str,
        cursor: bool,
    ) -> Result<wgpu::RenderPipeline, CustomColorError> {
        let function = if cursor {
            crate::custom_color::cursor_color_function(expression)
        } else {
            crate::custom_color::color_function(expression)
        }
        .map_err(CustomColorError)?;
        let call = if cursor {
            CUSTOM_CURSOR_CALL
        } else {
            CUSTOM_CALL
        };
        let source = [
            include_str!("shader.wgsl"),
            CUSTOM_INPUTS,
            &function,
            &include_str!("style.wgsl").replace(CUSTOM_MARKER, call),
        ]
        .concat();
        if source.len() > 64 * 1024 {
            return Err(CustomColorError(
                "custom color wrapper exceeds its source bound".into(),
            ));
        }
        // Native wgpu 30 scopes are thread-local guards. Pop every scope in
        // reverse order before waiting; safe shader creation still validates the
        // entire generated module and the real pipeline layout.
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("custom styled layer"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = create_styled_pipeline(device, &self.pipeline_layout, &shader);
        let validation = validation.pop();
        let internal = internal.pop();
        let memory = memory.pop();
        let failures = [
            pollster::block_on(validation),
            pollster::block_on(internal),
            pollster::block_on(memory),
        ];
        if let Some(error) = failures.into_iter().flatten().next() {
            return Err(CustomColorError(
                error.to_string().chars().take(4096).collect(),
            ));
        }
        Ok(pipeline)
    }

    pub fn clear_custom(&mut self) {
        self.custom.clear();
    }

    pub fn cached_custom(&self) -> usize {
        self.custom.len()
    }

    fn style_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("style"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniforms,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<StyleUniforms>() as u64),
                }),
            }],
        })
    }

    /// Rebinds the style block after the compositor replaced its uniform buffer.
    pub fn bind_uniforms(&mut self, device: &wgpu::Device, uniforms: &wgpu::Buffer) {
        self.style_group = Self::style_group(device, &self.style_layout, uniforms);
    }

    fn create_lut(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        lut: &LutData,
        frame: u64,
    ) -> CachedLut {
        let n = lut.size.max(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lut"),
            size: wgpu::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: n,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lut"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        Self::upload(queue, &texture, lut);
        CachedLut {
            texture,
            bind_group,
            serial: lut.serial,
            size: n,
            last_used: frame,
        }
    }

    fn upload(queue: &wgpu::Queue, texture: &wgpu::Texture, lut: &LutData) {
        let n = lut.size;
        let expected = (n as usize).pow(3) * 4;
        if lut.rgba.len() < expected {
            log::error!(
                "LUT {} has {} bytes, expected {expected}",
                lut.key,
                lut.rgba.len()
            );
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &lut.rgba[..expected],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(n * 4),
                rows_per_image: Some(n),
            },
            wgpu::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: n,
            },
        );
    }

    /// Uploads (or reuses) the texture of a LUT.
    pub fn prepare_lut(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        lut: &LutData,
        frame: u64,
    ) {
        match self.luts.get_mut(&lut.key) {
            Some(cached) if cached.size == lut.size.max(1) => {
                cached.last_used = frame;
                if cached.serial != lut.serial {
                    Self::upload(queue, &cached.texture, lut);
                    cached.serial = lut.serial;
                }
            }
            _ => {
                let cached = Self::create_lut(
                    device,
                    queue,
                    &self.lut_layout,
                    &self.lut_sampler,
                    lut,
                    frame,
                );
                self.luts.insert(lut.key, cached);
            }
        }
    }

    fn create_mask(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        mask: &MaskData,
        frame: u64,
    ) -> CachedMask {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("alpha mask"),
            size: wgpu::Extent3d {
                width: mask.width,
                height: mask.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("alpha mask"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        Self::upload_mask(queue, &texture, mask);
        CachedMask {
            texture,
            bind_group,
            serial: mask.serial,
            last_used: frame,
        }
    }

    fn upload_mask(queue: &wgpu::Queue, texture: &wgpu::Texture, mask: &MaskData) {
        let (w, h) = (mask.width, mask.height);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &mask.coverage[..w as usize * h as usize],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Uploads (or reuses) the texture of an alpha mask. Returns `false`, leaving the
    /// layer at full coverage, when the mask is incomplete or larger than the device
    /// allows.
    pub fn prepare_mask(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mask: &MaskData,
        frame: u64,
    ) -> bool {
        let limit = device.limits().max_texture_dimension_2d;
        if !mask.is_complete() || mask.width > limit || mask.height > limit {
            log::error!(
                "alpha mask {} ({}x{}, {} bytes) cannot be uploaded",
                mask.key,
                mask.width,
                mask.height,
                mask.coverage.len()
            );
            return false;
        }
        match self.masks.get_mut(&mask.key) {
            Some(cached)
                if cached.texture.width() == mask.width
                    && cached.texture.height() == mask.height =>
            {
                cached.last_used = frame;
                if cached.serial != mask.serial {
                    Self::upload_mask(queue, &cached.texture, mask);
                    cached.serial = mask.serial;
                }
            }
            _ => {
                let cached = Self::create_mask(
                    device,
                    queue,
                    &self.mask_layout,
                    &self.lut_sampler,
                    mask,
                    frame,
                );
                self.masks.insert(mask.key, cached);
            }
        }
        true
    }

    /// Draws a styled layer: `content` is the layer's texture bind group, the offsets
    /// point at its layer and style uniform blocks.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        content: &wgpu::BindGroup,
        layer_offset: u32,
        style_offset: u32,
        lut: Option<u64>,
        mask: Option<u64>,
        custom: Option<&wgpu::RenderPipeline>,
    ) {
        let lut = lut
            .and_then(|key| self.luts.get(&key))
            .unwrap_or(&self.identity);
        let mask = mask
            .and_then(|key| self.masks.get(&key))
            .unwrap_or(&self.identity_mask);
        pass.set_pipeline(custom.unwrap_or(&self.pipeline));
        pass.set_bind_group(0, content, &[layer_offset]);
        pass.set_bind_group(1, &self.style_group, &[style_offset]);
        pass.set_bind_group(2, &lut.bind_group, &[]);
        pass.set_bind_group(3, &mask.bind_group, &[]);
        pass.draw(0..4, 0..1);
    }

    pub fn evict_unused(&mut self, frame: u64) {
        let used = |last_used: u64| frame.saturating_sub(last_used) <= EVICT_AFTER_FRAMES;
        self.luts.retain(|_, cached| used(cached.last_used));
        self.masks.retain(|_, cached| used(cached.last_used));
    }

    /// Drops every cached LUT and mask texture (the identity textures and pipelines
    /// stay).
    pub fn release_luts(&mut self) {
        if !self.luts.is_empty() {
            self.luts = HashMap::new();
        }
        if !self.masks.is_empty() {
            self.masks = HashMap::new();
        }
    }

    /// Number of cached mask textures (for tests).
    pub fn cached_masks(&self) -> usize {
        self.masks.len()
    }

    /// Bytes of the cached mask textures (one per pixel).
    pub fn retained_mask_bytes(&self) -> u64 {
        self.masks
            .values()
            .map(|cached| u64::from(cached.texture.width()) * u64::from(cached.texture.height()))
            .sum()
    }

    /// Number of cached LUT textures (for tests).
    pub fn cached_luts(&self) -> usize {
        self.luts.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Affine2;

    #[test]
    fn neutral_color_changes_nothing() {
        let neutral = ColorStyle {
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            temperature: 0.0,
            gamma: 1.0,
        };
        for rgb in [[0.0, 0.5, 1.0], [0.2, 0.3, 0.4]] {
            let out = neutral.apply(rgb);
            for i in 0..3 {
                assert!((out[i] - rgb[i]).abs() < 1e-6, "{out:?}");
            }
        }
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5)
    }

    #[test]
    fn color_reference_values() {
        let style = |f: fn(&mut ColorStyle)| {
            let mut s = ColorStyle {
                brightness: 0.0,
                contrast: 0.0,
                saturation: 0.0,
                temperature: 0.0,
                gamma: 1.0,
            };
            f(&mut s);
            s
        };
        // Brightness adds, contrast spreads around the middle grey.
        assert!(close(
            style(|s| s.brightness = 0.25).apply([0.5; 3]),
            [0.75; 3]
        ));
        assert!(close(
            style(|s| s.contrast = 1.0).apply([0.75; 3]),
            [1.0; 3]
        ));
        assert!(close(
            style(|s| s.contrast = -1.0).apply([0.9, 0.1, 0.3]),
            [0.5; 3]
        ));
        // Saturation -1 leaves the luma (BT.709 weights).
        let grey = style(|s| s.saturation = -1.0).apply([1.0, 0.0, 0.0]);
        assert!(close(grey, [0.2126; 3]), "{grey:?}");
        // Gamma 2 is a square root.
        assert!(close(style(|s| s.gamma = 2.0).apply([0.25; 3]), [0.5; 3]));
        // Warmer: more red, a little more green, less blue.
        let warm = style(|s| s.temperature = 1.0).apply([0.5; 3]);
        assert!(close(warm, [0.65, 0.525, 0.35]), "{warm:?}");
    }

    #[test]
    fn scaling_changes_pixel_sizes_only() {
        let mut style = LayerStyle {
            corner_radius: 10.0,
            mask: Some(MaskStyle {
                ellipse: false,
                rect: [0.1, 0.2, 0.9, 0.8],
                radius: 4.0,
                feather: 6.0,
                invert: false,
            }),
            border: Some(BorderStyle {
                color: [1.0; 4],
                width: 3.0,
            }),
            shadow: Some(ShadowStyle {
                color: [0.0, 0.0, 0.0, 0.5],
                offset: [10.0, 20.0],
                blur: 12.0,
            }),
            glow: Some(GlowStyle {
                color: [1.0; 4],
                radius: 8.0,
                intensity: 1.0,
            }),
            spotlight: Some(SpotlightStyle {
                rect: [0.4, 0.4, 0.6, 0.6],
                feather: 20.0,
                dim: 0.5,
            }),
            ..LayerStyle::default()
        };
        style.scale(0.5, 0.25);
        let s = 0.375;
        let spotlight = style.spotlight.unwrap();
        assert_eq!(
            spotlight.rect,
            [0.4, 0.4, 0.6, 0.6],
            "unit square, unchanged"
        );
        assert_eq!(spotlight.feather, 20.0 * s);
        assert_eq!(style.corner_radius, 10.0 * s);
        let mask = style.mask.unwrap();
        assert_eq!(mask.rect, [0.1, 0.2, 0.9, 0.8], "unit square, unchanged");
        assert_eq!((mask.radius, mask.feather), (4.0 * s, 6.0 * s));
        assert_eq!(style.border.unwrap().width, 3.0 * s);
        let shadow = style.shadow.unwrap();
        assert_eq!(shadow.offset, [5.0, 5.0]);
        assert_eq!(shadow.blur, 12.0 * s);
        assert_eq!(style.glow.unwrap().radius, 8.0 * s);
    }

    #[test]
    fn uniforms_carry_the_layer_size_and_solid_tint() {
        let mut layer = Layer::new(
            LayerContent::Solid([1.0, 0.5, 0.0, 0.8]),
            Affine2::rect([50.0, 50.0], [40.0, 20.0], 90.0),
        );
        layer.opacity = 0.5;
        let u = uniforms(&layer, &LayerStyle::default());
        assert!((u.size[0] - 40.0).abs() < 1e-4 && (u.size[1] - 20.0).abs() < 1e-4);
        assert_eq!(u.tint, [1.0, 0.5, 0.0, 0.8]);
        assert_eq!(u.params[0], 0.5);
        assert_eq!(u.key_color[3], 0.0, "no chroma key");
        assert_eq!(u.size[3], 0.0, "no LUT");
        assert_eq!(u.params[3], 0.0, "no spotlight");
        // The offscreen copy for the shadow and glow is drawn at full opacity.
        let opaque = u.opaque();
        assert_eq!(opaque.params[0], 1.0);
        assert_eq!(opaque.params[1..], u.params[1..]);

        let lit = SpotlightStyle {
            rect: [0.25, 0.0, 0.75, 1.0],
            feather: 6.0,
            dim: 1.5,
        };
        let u = uniforms(
            &layer,
            &LayerStyle {
                spotlight: Some(lit),
                ..LayerStyle::default()
            },
        );
        assert_eq!(u.params[3], 1.0, "dim clamped");
        assert_eq!(u.spotlight, lit.rect);
        assert_eq!(u.soft_edges[1], 6.0);
    }
}
