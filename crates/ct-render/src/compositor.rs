//! Draws scenes: textured quads for media and annotations, plus region effects.
//!
//! Layers are drawn bottom to top in one render pass. Blur, pixelate and magnify read what is
//! below them, so the pass is split there: the target is copied to a backdrop texture
//! and the effect samples that copy. Layers with a shadow or glow split it too: they
//! are drawn alone into an offscreen texture, whose blurred alpha goes under them.
//! Groups of layers that fade as one picture are drawn into an offscreen texture of
//! their own, which then goes onto the target with the group's opacity.
//!
//! Blurs sample at most [`MAX_SIGMA`] texels: larger ones blur a copy of their source
//! reduced by box filtering, so that they look the same at every output size and cost
//! about the same as smaller ones.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use crate::procedural::ProceduralPipeline;
use crate::style::{self, CustomColorError, StyleRenderer};
use crate::{
    Affine2, EffectKind, FORMAT, ImageData, Layer, LayerContent, LayerStyle, RenderTarget, Scene,
};

/// Uniform block stride (minimum dynamic offset alignment on all backends).
const UNIFORM_STRIDE: u64 = 256;
// Every uniform block fits into its slot.
const _: () = assert!(
    std::mem::size_of::<EffectUniforms>() <= UNIFORM_STRIDE as usize
        && std::mem::size_of::<style::StyleUniforms>() <= UNIFORM_STRIDE as usize
);
/// Frames a texture may stay unused before it is freed.
const EVICT_AFTER_FRAMES: u64 = 240;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LayerUniforms {
    m: [f32; 4],
    t: [f32; 4],
    perspective: [f32; 4],
    uv: [f32; 4],
    tint: [f32; 4],
    fade: [f32; 4],
    flags: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct EffectUniforms {
    m: [f32; 4],
    t: [f32; 4],
    perspective: [f32; 4],
    inv: [f32; 4],
    inv_t: [f32; 4],
    inv_perspective: [f32; 4],
    shape: [f32; 4],
    params: [f32; 4],
    color: [f32; 4],
    source: [f32; 4],
    knockout: [f32; 4],
    knockout_t: [f32; 4],
    grid: [f32; 4],
}

struct CachedTexture {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    serial: u64,
    size: [u32; 2],
    last_used: u64,
}

/// Copies of the target that effects read from, sized like the target.
struct Scratch {
    size: [u32; 2],
    backdrop: wgpu::Texture,
    /// A styled layer drawn alone (for its shadow and glow).
    layer: wgpu::Texture,
    /// The layers of a group (see [`crate::LayerGroup`]), and its layer bind group
    /// that draws them onto the target.
    group: wgpu::Texture,
    group_layer: wgpu::BindGroup,
    backdrop_group: wgpu::BindGroup,
    layer_group: wgpu::BindGroup,
    /// Textures of the blur passes by reduction factor (1: full resolution).
    levels: HashMap<u32, BlurLevel>,
}

/// Textures of blurs at the target's size divided by a reduction factor.
struct BlurLevel {
    /// The source reduced by box filtering, and its effect bind group (reduced levels
    /// only).
    reduced: Option<(wgpu::Texture, wgpu::BindGroup)>,
    /// Output of the horizontal pass.
    blurred: wgpu::Texture,
    /// `blurred` for the vertical pass of region blurs.
    blurred_group: wgpu::BindGroup,
    /// `blurred` and the offscreen layer for the shadow and glow passes.
    underlay_group: wgpu::BindGroup,
    last_used: u64,
}

/// Consecutive draws `start..end` of one layer group, and the layer uniforms that draw
/// its picture onto the target.
struct GroupRun {
    start: usize,
    end: usize,
    slot: usize,
}

struct EffectPipelines {
    layout: wgpu::BindGroupLayout,
    /// Like `layout`, plus the offscreen layer (shadow and glow passes).
    underlay_layout: wgpu::BindGroupLayout,
    reduce: wgpu::RenderPipeline,
    blur_h: wgpu::RenderPipeline,
    blur_v: wgpu::RenderPipeline,
    blur_replace: wgpu::RenderPipeline,
    pixelate: wgpu::RenderPipeline,
    magnify: wgpu::RenderPipeline,
    highlight: wgpu::RenderPipeline,
    spotlight: wgpu::RenderPipeline,
}

/// One draw of the frame, with its uniform slot(s).
enum Draw {
    Layer {
        slot: usize,
    },
    Styled {
        slot: usize,
        style_slot: usize,
        /// Key of the LUT texture.
        lut: Option<u64>,
        /// Key of the alpha mask texture.
        mask: Option<u64>,
        custom: Option<wgpu::RenderPipeline>,
        underlay: Option<Underlay>,
    },
    Blur {
        replace: bool,
        blur: BlurPasses,
        vertical: usize,
    },
    Pixelate {
        slot: usize,
    },
    Magnify {
        slot: usize,
    },
    Highlight {
        slot: usize,
    },
    Spotlight {
        slot: usize,
    },
    Procedural {
        slot: usize,
    },
}

pub struct Compositor {
    /// Renders nested compositions, mattes and exposures offscreen. Its textures are
    /// released once scenes stop needing it (see `prepared_used`); its pipelines are
    /// kept, so the next group or transition does not stall a frame rebuilding them.
    prepared: Option<Box<crate::matte::SceneRenderer>>,
    /// Frame that last used `prepared`.
    prepared_used: u64,
    /// Frame that last used `scratch`.
    scratch_used: u64,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    replace_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    effects: EffectPipelines,
    procedural: ProceduralPipeline,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    uniform_capacity: u64,
    textures: HashMap<u64, CachedTexture>,
    white: CachedTexture,
    /// Effect bind group for effects that sample no texture (highlight, spotlight).
    white_effect: wgpu::BindGroup,
    scratch: Option<Scratch>,
    style: StyleRenderer,
    frame: u64,
}

/// A uniform block (binding 0), a texture (1) and its sampler (2); with `second_texture`
/// another texture (3).
fn bind_group_layout(
    device: &wgpu::Device,
    label: &str,
    uniform_size: usize,
    second_texture: bool,
) -> wgpu::BindGroupLayout {
    let texture = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let mut entries = vec![
        wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(uniform_size as u64),
            },
            count: None,
        },
        texture(1),
        wgpu::BindGroupLayoutEntry {
            binding: 2,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
    ];
    if second_texture {
        entries.push(texture(3));
    }
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

pub(crate) fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    fragment: &str,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(fragment),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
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
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// `dst * src` for color; destination alpha unchanged.
const MULTIPLY: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Dst,
        dst_factor: wgpu::BlendFactor::Zero,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

impl Compositor {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("compositor"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let layout =
            bind_group_layout(device, "layer", std::mem::size_of::<LayerUniforms>(), false);
        let premultiplied = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let pipeline = create_pipeline(device, &layout, &shader, "fs_main", premultiplied);
        let replace_pipeline = create_pipeline(device, &layout, &shader, "fs_main", None);

        let effect_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("effects"),
            source: wgpu::ShaderSource::Wgsl(include_str!("effects.wgsl").into()),
        });
        let effect_size = std::mem::size_of::<EffectUniforms>();
        let effect_layout = bind_group_layout(device, "effect", effect_size, false);
        let underlay_layout = bind_group_layout(device, "underlay", effect_size, true);
        let effects = EffectPipelines {
            blur_replace: create_pipeline(
                device,
                &effect_layout,
                &effect_shader,
                "fs_blur_v",
                None,
            ),
            reduce: create_pipeline(device, &effect_layout, &effect_shader, "fs_reduce", None),
            blur_h: create_pipeline(device, &effect_layout, &effect_shader, "fs_blur_h", None),
            blur_v: create_pipeline(
                device,
                &effect_layout,
                &effect_shader,
                "fs_blur_v",
                premultiplied,
            ),
            pixelate: create_pipeline(
                device,
                &effect_layout,
                &effect_shader,
                "fs_pixelate",
                premultiplied,
            ),
            magnify: create_pipeline(
                device,
                &effect_layout,
                &effect_shader,
                "fs_magnify",
                premultiplied,
            ),
            highlight: create_pipeline(
                device,
                &effect_layout,
                &effect_shader,
                "fs_highlight",
                Some(MULTIPLY),
            ),
            spotlight: create_pipeline(
                device,
                &effect_layout,
                &effect_shader,
                "fs_spotlight",
                premultiplied,
            ),
            layout: effect_layout,
            underlay_layout,
        };

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("layer"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniform_capacity = 16;
        let uniforms = Self::uniform_buffer(device, uniform_capacity);
        let white_image = ImageData {
            key: u64::MAX,
            serial: 1,
            width: 1,
            height: 1,
            rgba: std::sync::Arc::new(vec![255; 4]),
        };
        let white =
            Self::create_texture(device, queue, &layout, &uniforms, &sampler, &white_image, 0);
        let white_effect = Self::bind_group(
            device,
            &effects.layout,
            &uniforms,
            effect_size,
            &sampler,
            &white.texture,
            None,
        );
        let style = StyleRenderer::new(
            device,
            queue,
            &layout,
            &uniforms,
            &effect_shader,
            &effects.layout,
            &effects.underlay_layout,
        );
        Self {
            prepared: None,
            prepared_used: 0,
            scratch_used: 0,
            device: device.clone(),
            queue: queue.clone(),
            pipeline,
            replace_pipeline,
            layout,
            effects,
            procedural: ProceduralPipeline::new(device, &uniforms),
            sampler,
            uniforms,
            uniform_capacity,
            textures: HashMap::new(),
            white,
            white_effect,
            scratch: None,
            style,
            frame: 0,
        }
    }

    fn uniform_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("layer uniforms"),
            size: capacity * UNIFORM_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn create_texture(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        image: &ImageData,
        frame: u64,
    ) -> CachedTexture {
        let texture = Self::texture(
            device,
            [image.width, image.height],
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let bind_group = Self::bind_group(
            device,
            layout,
            uniforms,
            std::mem::size_of::<LayerUniforms>(),
            sampler,
            &texture,
            None,
        );
        let cached = CachedTexture {
            texture,
            bind_group,
            serial: image.serial,
            size: [image.width, image.height],
            last_used: frame,
        };
        Self::upload(queue, &cached.texture, image);
        cached
    }

    fn texture(device: &wgpu::Device, size: [u32; 2], usage: wgpu::TextureUsages) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("compositor texture"),
            size: wgpu::Extent3d {
                width: size[0].max(1),
                height: size[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage,
            view_formats: &[],
        })
    }

    /// A bind group of `layout` (see [`bind_group_layout`]); `second` goes to binding 3.
    fn bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
        uniform_size: usize,
        sampler: &wgpu::Sampler,
        texture: &wgpu::Texture,
        second: Option<&wgpu::Texture>,
    ) -> wgpu::BindGroup {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let second = second.map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniforms,
                    offset: 0,
                    size: wgpu::BufferSize::new(uniform_size as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ];
        if let Some(second) = &second {
            entries.push(wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(second),
            });
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("compositor"),
            layout,
            entries: &entries,
        })
    }

    fn upload(queue: &wgpu::Queue, texture: &wgpu::Texture, image: &ImageData) {
        let expected = image.width as usize * image.height as usize * 4;
        if image.rgba.len() < expected {
            log::error!(
                "layer image {} has {} bytes, expected {expected}",
                image.key,
                image.rgba.len()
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
            &image.rgba[..expected],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: Some(image.height),
            },
            wgpu::Extent3d {
                width: image.width,
                height: image.height,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Uploads (or reuses) the texture for an image layer. Textures always hold
    /// premultiplied alpha: a `straight` image is converted while uploading.
    fn prepare_image(&mut self, image: &ImageData, straight: bool) {
        let frame = self.frame;
        let premultiplied;
        let image = if straight {
            if self.textures.get(&image.key).is_some_and(|cached| {
                cached.size == [image.width, image.height] && cached.serial == image.serial
            }) {
                image
            } else {
                premultiplied = premultiplied_copy(image);
                &premultiplied
            }
        } else {
            image
        };
        match self.textures.get_mut(&image.key) {
            Some(cached) if cached.size == [image.width, image.height] => {
                cached.last_used = frame;
                if cached.serial != image.serial {
                    Self::upload(&self.queue, &cached.texture, image);
                    cached.serial = image.serial;
                }
            }
            _ => {
                let cached = Self::create_texture(
                    &self.device,
                    &self.queue,
                    &self.layout,
                    &self.uniforms,
                    &self.sampler,
                    image,
                    frame,
                );
                self.textures.insert(image.key, cached);
            }
        }
    }

    fn effect_group(&self, texture: &wgpu::Texture) -> wgpu::BindGroup {
        Self::bind_group(
            &self.device,
            &self.effects.layout,
            &self.uniforms,
            std::mem::size_of::<EffectUniforms>(),
            &self.sampler,
            texture,
            None,
        )
    }

    /// A texture effects draw into and read from.
    fn scratch_texture(&self, size: [u32; 2]) -> wgpu::Texture {
        let usage = wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT;
        Self::texture(&self.device, size, usage)
    }

    /// Creates the backdrop, offscreen layer, group and full resolution blur textures
    /// for a target of `size`.
    fn prepare_scratch(&mut self, size: [u32; 2]) {
        if self.scratch.as_ref().is_some_and(|s| s.size == size) {
            return;
        }
        let backdrop = self.scratch_texture(size);
        let layer = self.scratch_texture(size);
        // Backdrop effects inside a group copy it like the target.
        let group = Self::texture(
            &self.device,
            size,
            wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let mut scratch = Scratch {
            size,
            backdrop_group: self.effect_group(&backdrop),
            layer_group: self.effect_group(&layer),
            group_layer: Self::bind_group(
                &self.device,
                &self.layout,
                &self.uniforms,
                std::mem::size_of::<LayerUniforms>(),
                &self.sampler,
                &group,
                None,
            ),
            backdrop,
            layer,
            group,
            levels: HashMap::new(),
        };
        let full = self.blur_level(&scratch, 1);
        scratch.levels.insert(1, full);
        self.scratch = Some(scratch);
    }

    /// Creates (or keeps) the textures of blurs reduced by `factor`.
    fn prepare_level(&mut self, factor: u32) {
        let frame = self.frame;
        let Some(scratch) = &self.scratch else {
            return;
        };
        if !scratch.levels.contains_key(&factor) {
            let level = self.blur_level(scratch, factor);
            if let Some(scratch) = &mut self.scratch {
                scratch.levels.insert(factor, level);
            }
        }
        if let Some(level) = self
            .scratch
            .as_mut()
            .and_then(|s| s.levels.get_mut(&factor))
        {
            level.last_used = frame;
        }
    }

    fn blur_level(&self, scratch: &Scratch, factor: u32) -> BlurLevel {
        let size = scratch.size.map(|v| v.div_ceil(factor));
        let blurred = self.scratch_texture(size);
        let reduced = (factor > 1).then(|| {
            let texture = self.scratch_texture(size);
            let group = self.effect_group(&texture);
            (texture, group)
        });
        BlurLevel {
            reduced,
            blurred_group: self.effect_group(&blurred),
            underlay_group: Self::bind_group(
                &self.device,
                &self.effects.underlay_layout,
                &self.uniforms,
                std::mem::size_of::<EffectUniforms>(),
                &self.sampler,
                &blurred,
                Some(&scratch.layer),
            ),
            blurred,
            last_used: self.frame,
        }
    }

    fn ensure_uniform_capacity(&mut self, slots: usize) {
        if slots as u64 <= self.uniform_capacity {
            return;
        }
        self.uniform_capacity = (slots as u64).next_power_of_two();
        self.uniforms = Self::uniform_buffer(&self.device, self.uniform_capacity);
        // Bind groups reference the old buffer: rebuild them.
        for cached in self
            .textures
            .values_mut()
            .chain(std::iter::once(&mut self.white))
        {
            cached.bind_group = Self::bind_group(
                &self.device,
                &self.layout,
                &self.uniforms,
                std::mem::size_of::<LayerUniforms>(),
                &self.sampler,
                &cached.texture,
                None,
            );
        }
        self.white_effect = self.effect_group(&self.white.texture);
        self.style.bind_uniforms(&self.device, &self.uniforms);
        self.procedural.rebind(&self.device, &self.uniforms);
        if let Some(scratch) = self.scratch.take() {
            self.prepare_scratch(scratch.size);
        }
    }

    /// Renders the scene, using its non-custom picture for failed custom effects.
    /// Use [`Self::render_checked`] when errors must be surfaced (preview/export).
    pub fn render(&mut self, scene: &Scene, target: &RenderTarget) {
        let _ = self.render_checked(scene, target);
    }

    /// Renders `scene` into `target` (which must have the scene's size). Failed
    /// custom effects use the ordinary styled draw, and the first error is returned
    /// after rendering, including failures in nested compositions/mattes/exposure.
    /// This does not turn arbitrary device loss or existing renderer faults into
    /// recoverable custom-effect errors.
    pub fn render_checked(
        &mut self,
        scene: &Scene,
        target: &RenderTarget,
    ) -> Result<(), CustomColorError> {
        let mut custom_error = None;
        let prepared = if scene.layers.iter().any(|layer| {
            layer.matte.is_some()
                || matches!(
                    layer.content,
                    LayerContent::Composition(_) | LayerContent::Exposure(_)
                )
        }) {
            let renderer = self.prepared.get_or_insert_with(|| {
                Box::new(crate::matte::SceneRenderer::new(&self.device, &self.queue))
            });
            Some(renderer.prepare(
                scene,
                target.size,
                &self.device,
                &self.queue,
                &mut custom_error,
            ))
        } else {
            None
        };
        let scene = prepared.as_ref().unwrap_or(scene);
        self.frame += 1;
        if prepared.is_some() {
            self.prepared_used = self.frame;
        }
        let size = target.size;
        let [w, h] = [size[0] as f32, size[1] as f32];

        // Plan the draws and fill their uniform slots.
        let mut blocks: Vec<u8> = Vec::new();
        let mut push = |bytes: &[u8]| {
            let slot = blocks.len() / UNIFORM_STRIDE as usize;
            blocks.resize(blocks.len() + UNIFORM_STRIDE as usize, 0);
            blocks[slot * UNIFORM_STRIDE as usize..][..bytes.len()].copy_from_slice(bytes);
            slot
        };
        let mut draws = Vec::with_capacity(scene.layers.len());
        let mut needs_scratch = false;
        // Reduction factors of the blurs.
        let mut levels = Vec::new();
        for layer in &scene.layers {
            if layer
                .style
                .as_ref()
                .is_some_and(|s| s.custom_color.is_some())
                && matches!(
                    &layer.content,
                    LayerContent::Procedural(_) | LayerContent::Effect(_)
                )
            {
                custom_error.get_or_insert_with(|| {
                    CustomColorError("custom color requires picture content".into())
                });
            }
            let draw = match &layer.content {
                LayerContent::Composition(_) | LayerContent::Exposure(_) => {
                    unreachable!("compositions were rendered offscreen")
                }
                LayerContent::Rendered { key, texture } => {
                    let bind_group = Self::bind_group(
                        &self.device,
                        &self.layout,
                        &self.uniforms,
                        std::mem::size_of::<LayerUniforms>(),
                        &self.sampler,
                        texture,
                        None,
                    );
                    self.textures.insert(
                        *key,
                        CachedTexture {
                            texture: texture.clone(),
                            bind_group,
                            serial: 0,
                            size: [texture.width(), texture.height()],
                            last_used: self.frame,
                        },
                    );
                    self.plan_layer(layer, size, &mut push, &mut levels, &mut custom_error)
                }
                LayerContent::Image(image) | LayerContent::PremultipliedImage(image) => {
                    self.prepare_image(image, matches!(layer.content, LayerContent::Image(_)));
                    self.plan_layer(layer, size, &mut push, &mut levels, &mut custom_error)
                }
                LayerContent::Solid(_) => {
                    self.plan_layer(layer, size, &mut push, &mut levels, &mut custom_error)
                }
                LayerContent::Procedural(content) => Draw::Procedural {
                    slot: push(bytemuck::bytes_of(&crate::procedural::uniforms(
                        layer, content, w, h,
                    ))),
                },
                LayerContent::Effect(effect) => {
                    let Some(base) = effect_uniforms(layer, effect.ellipse, effect.feather, w, h)
                    else {
                        continue;
                    };
                    match effect.kind {
                        EffectKind::Blur { radius } => {
                            // The vertical pass draws the region's quad, which a
                            // corner pin can move beyond the affine rectangle.
                            let drawn = match layer.perspective {
                                Some(perspective) => projected_bounds(perspective, 1.0, size),
                                None => bounds(&layer.transform, 1.0, size),
                            };
                            let (blur, source) =
                                plan_blur(blur_sigma(radius), drawn, [0.0; 2], size, &mut push);
                            levels.push(blur.factor);
                            let mut vertical = base;
                            vertical.params[0] = source.sigma;
                            vertical.source = source.uniforms;
                            Draw::Blur {
                                replace: layer.replace,
                                blur,
                                vertical: push(bytemuck::bytes_of(&vertical)),
                            }
                        }
                        EffectKind::Pixelate { block } => {
                            needs_scratch = true;
                            let mut u = base;
                            u.params[0] = block.max(1.0);
                            Draw::Pixelate {
                                slot: push(bytemuck::bytes_of(&u)),
                            }
                        }
                        EffectKind::Magnify { zoom } => {
                            needs_scratch = true;
                            let mut u = base;
                            u.params[0] = zoom.max(1.0);
                            Draw::Magnify {
                                slot: push(bytemuck::bytes_of(&u)),
                            }
                        }
                        EffectKind::Highlight { color, strength } => {
                            let mut u = base;
                            u.params[0] = strength.clamp(0.0, 1.0);
                            u.color = [color[0], color[1], color[2], 1.0];
                            Draw::Highlight {
                                slot: push(bytemuck::bytes_of(&u)),
                            }
                        }
                        EffectKind::Spotlight { dim } => {
                            let mut u = base;
                            u.params[0] = dim.clamp(0.0, 1.0);
                            // Drawn over the whole target.
                            u.m = [w, 0.0, 0.0, h];
                            u.t = [0.0, 0.0, w, h];
                            u.perspective = [0.0, 0.0, 1.0, 0.0];
                            Draw::Spotlight {
                                slot: push(bytemuck::bytes_of(&u)),
                            }
                        }
                    }
                }
            };
            draws.push((draw, layer));
        }
        // Layer groups: invisible ones are left out, the others are drawn offscreen in
        // runs of consecutive draws.
        draws.retain(|(_, layer)| layer.group.is_none_or(|g| g.opacity > 0.0));
        let mut groups: Vec<GroupRun> = Vec::new();
        let mut last_group = None;
        for (i, (_, layer)) in draws.iter().enumerate() {
            let Some(group) = layer.group else {
                last_group = None;
                continue;
            };
            match groups.last_mut() {
                Some(run) if last_group == Some(group.id) => run.end = i + 1,
                _ => groups.push(GroupRun {
                    start: i,
                    end: i + 1,
                    slot: push(bytemuck::bytes_of(&group_uniforms(group.opacity, w, h))),
                }),
            }
            last_group = Some(group.id);
        }
        needs_scratch |= !groups.is_empty();
        let slots = blocks.len() / UNIFORM_STRIDE as usize;
        self.ensure_uniform_capacity(slots);
        if needs_scratch || !levels.is_empty() {
            self.scratch_used = self.frame;
            self.prepare_scratch(size);
            for factor in levels {
                self.prepare_level(factor);
            }
        }
        if !blocks.is_empty() {
            self.queue.write_buffer(&self.uniforms, 0, &blocks);
        }

        let bg = scene.background;
        let mut load = wgpu::LoadOp::Clear(wgpu::Color {
            // Premultiplied clear color.
            r: (bg[0] * bg[3]) as f64,
            g: (bg[1] * bg[3]) as f64,
            b: (bg[2] * bg[3]) as f64,
            a: bg[3] as f64,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("composite"),
            });
        let offset = |slot: usize| [(slot as u64 * UNIFORM_STRIDE) as u32];
        let mut index = 0;
        // The styled layer whose shadow and glow are drawn already.
        let mut underlay_done = None;
        // The group being drawn, and how the next pass into its texture starts.
        let mut open: Option<&GroupRun> = None;
        let mut group_load = wgpu::LoadOp::Load;
        loop {
            // A finished group goes onto the target.
            if let Some(run) = open.filter(|run| index >= run.end) {
                let scratch = self.scratch.as_ref().expect("prepared for groups");
                let mut pass = begin_pass(&mut encoder, &target.view, load);
                load = wgpu::LoadOp::Load;
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &scratch.group_layer, &offset(run.slot));
                pass.draw(0..4, 0..1);
                open = None;
            }
            if index >= draws.len() && open.is_none() && matches!(load, wgpu::LoadOp::Load) {
                break;
            }
            // The next group starts on a cleared texture.
            if open.is_none()
                && let Some(run) = groups.iter().find(|run| run.start == index)
            {
                open = Some(run);
                group_load = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            }
            // The draws up to the end of the group, or up to the next one, go into the
            // group's texture or onto the target.
            let group_view;
            let (view, texture, pass_load, end) = match open {
                Some(run) => {
                    let scratch = self.scratch.as_ref().expect("prepared for groups");
                    group_view = view_of(&scratch.group);
                    (&group_view, &scratch.group, group_load, run.end)
                }
                None => {
                    let next = groups.iter().map(|run| run.start).find(|&s| s >= index);
                    (
                        &target.view,
                        &target.texture,
                        load,
                        next.unwrap_or(draws.len()),
                    )
                }
            };
            // One pass up to the next effect that reads the backdrop, or the next layer
            // with a shadow or glow still to draw.
            {
                let mut pass = begin_pass(&mut encoder, view, pass_load);
                while index < end {
                    let (draw, layer) = &draws[index];
                    match draw {
                        Draw::Layer { slot } => {
                            if let Some(bind_group) = self.content_group(layer) {
                                pass.set_pipeline(if layer.replace {
                                    &self.replace_pipeline
                                } else {
                                    &self.pipeline
                                });
                                pass.set_bind_group(0, bind_group, &offset(*slot));
                                pass.draw(0..4, 0..1);
                            }
                        }
                        Draw::Styled {
                            underlay: Some(_), ..
                        } if underlay_done != Some(index) => break,
                        Draw::Styled {
                            slot,
                            style_slot,
                            lut,
                            mask,
                            custom,
                            ..
                        } => {
                            // A stand-in for a later layer casts its shadow and glow only.
                            let shown = !layer.style.as_ref().is_some_and(|s| s.underlay_only);
                            if let Some(content) = self.content_group(layer).filter(|_| shown) {
                                let [layer_offset] = offset(*slot);
                                let [style_offset] = offset(*style_slot);
                                self.style.draw(
                                    &mut pass,
                                    content,
                                    layer_offset,
                                    style_offset,
                                    *lut,
                                    *mask,
                                    custom.as_ref(),
                                );
                            }
                        }
                        Draw::Highlight { slot } | Draw::Spotlight { slot } => {
                            let pipeline = if matches!(draw, Draw::Highlight { .. }) {
                                &self.effects.highlight
                            } else {
                                &self.effects.spotlight
                            };
                            pass.set_pipeline(pipeline);
                            // The bound texture is unused by these effects.
                            pass.set_bind_group(0, &self.white_effect, &offset(*slot));
                            pass.draw(0..4, 0..1);
                        }
                        Draw::Procedural { slot } => {
                            pass.set_pipeline(&self.procedural.pipeline);
                            pass.set_bind_group(0, &self.procedural.bind_group, &offset(*slot));
                            pass.draw(0..4, 0..1);
                        }
                        Draw::Blur { .. } | Draw::Pixelate { .. } | Draw::Magnify { .. } => break,
                    }
                    index += 1;
                }
            }
            match open {
                Some(_) => group_load = wgpu::LoadOp::Load,
                None => load = wgpu::LoadOp::Load,
            }
            if index >= end {
                // The end of a group, the start of one, or the end of the scene.
                continue;
            }
            let (draw, layer) = &draws[index];
            let scratch = self.scratch.as_ref().expect("prepared for effects");
            match draw {
                Draw::Styled {
                    slot,
                    lut,
                    mask,
                    custom,
                    underlay: Some(underlay),
                    ..
                } => {
                    if let Some(content) = self.content_group(layer) {
                        let [layer_offset] = offset(*slot);
                        // Drawn alone at full opacity: the shadow and glow passes apply
                        // the opacity themselves.
                        let [style_offset] = offset(underlay.style);
                        self.draw_underlay(&mut encoder, view, scratch, underlay, |pass| {
                            self.style.draw(
                                pass,
                                content,
                                layer_offset,
                                style_offset,
                                *lut,
                                *mask,
                                custom.as_ref(),
                            )
                        });
                    }
                    // The next pass draws the layer over it.
                    underlay_done = Some(index);
                    continue;
                }
                Draw::Blur {
                    blur,
                    vertical,
                    replace,
                } => {
                    copy_whole(&mut encoder, texture, &scratch.backdrop, size);
                    let level =
                        self.blur_passes(&mut encoder, scratch, &scratch.backdrop_group, blur);
                    let mut pass = begin_pass(&mut encoder, view, wgpu::LoadOp::Load);
                    pass.set_pipeline(if *replace {
                        &self.effects.blur_replace
                    } else {
                        &self.effects.blur_v
                    });
                    pass.set_bind_group(0, &level.blurred_group, &offset(*vertical));
                    pass.draw(0..4, 0..1);
                }
                Draw::Pixelate { slot } | Draw::Magnify { slot } => {
                    copy_whole(&mut encoder, texture, &scratch.backdrop, size);
                    let pipeline = if matches!(draw, Draw::Pixelate { .. }) {
                        &self.effects.pixelate
                    } else {
                        &self.effects.magnify
                    };
                    let mut pass = begin_pass(&mut encoder, view, wgpu::LoadOp::Load);
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, &scratch.backdrop_group, &offset(*slot));
                    pass.draw(0..4, 0..1);
                }
                _ => unreachable!("only backdrop effects and underlays end a pass"),
            }
            index += 1;
        }
        self.queue.submit([encoder.finish()]);
        // Offscreen pictures change every frame; retaining 240 full-size copies
        // would exhaust GPU memory. Submitted commands retain their own handles.
        for layer in &scene.layers {
            if let LayerContent::Rendered { key, .. } = layer.content {
                self.textures.remove(&key);
            }
        }
        self.evict_unused();
        custom_error.map_or(Ok(()), Err)
    }

    fn evict_unused(&mut self) {
        let frame = self.frame;
        let used = |last_used: u64| frame.saturating_sub(last_used) <= EVICT_AFTER_FRAMES;
        self.textures.retain(|_, cached| used(cached.last_used));
        if let Some(scratch) = &mut self.scratch {
            scratch
                .levels
                .retain(|&factor, level| factor == 1 || used(level.last_used));
        }
        // Nested renderers and effect copies only advance their own frames while
        // they are used: after a project switch or once the last group, matte or
        // effect is gone, their target-size textures would otherwise stay forever.
        if !used(self.scratch_used) {
            self.scratch = None;
        }
        if !used(self.prepared_used)
            && let Some(prepared) = &mut self.prepared
        {
            prepared.release_textures();
        }
        self.style.evict_unused(frame);
    }

    /// Releases every retained texture (layer images, effect copies, LUTs), also in
    /// nested renderers, but keeps the pipelines: using them again only re-uploads.
    /// Cheap when nothing is retained.
    pub(crate) fn release_textures(&mut self) {
        if !self.textures.is_empty() {
            self.textures = HashMap::new();
        }
        self.scratch = None;
        self.style.release_luts();
        if let Some(prepared) = &mut self.prepared {
            prepared.release_textures();
        }
    }

    /// Whether the renderer for nested compositions, mattes and exposures exists
    /// (for diagnostics and tests). It outlives the textures it releases.
    pub fn has_nested_renderer(&self) -> bool {
        self.prepared.is_some()
    }

    /// Explicit retry boundary for successful/failed custom pipelines. Each
    /// renderer has at most 32 entries; this also clears its nested renderers.
    pub fn clear_custom_color_cache(&mut self) {
        self.style.clear_custom();
        if let Some(prepared) = &mut self.prepared {
            prepared.clear_custom_color_cache();
        }
    }

    /// Own custom cache slots, including negative entries (not nested caches).
    pub fn cached_custom_colors(&self) -> usize {
        self.style.cached_custom()
    }

    /// Number of cached layer textures (for diagnostics and tests).
    pub fn cached_textures(&self) -> usize {
        self.textures.len()
    }

    /// Retained RGBA layer and scratch texture bytes, including nested renderers.
    /// Excludes caller-owned targets, transient submitted frames, LUTs and buffers.
    pub fn retained_texture_bytes(&self) -> u64 {
        let bytes =
            |texture: &wgpu::Texture| u64::from(texture.width()) * u64::from(texture.height()) * 4;
        let images: u64 = self
            .textures
            .values()
            .map(|cached| bytes(&cached.texture))
            .sum();
        let scratch = self.scratch.as_ref().map_or(0, |scratch| {
            bytes(&scratch.backdrop)
                + bytes(&scratch.layer)
                + bytes(&scratch.group)
                + scratch
                    .levels
                    .values()
                    .map(|level| {
                        bytes(&level.blurred)
                            + level
                                .reduced
                                .as_ref()
                                .map_or(0, |(texture, _)| bytes(texture))
                    })
                    .sum::<u64>()
        });
        images
            + scratch
            + self.style.retained_mask_bytes()
            + self
                .prepared
                .as_ref()
                .map_or(0, |prepared| prepared.retained_texture_bytes())
    }

    /// Number of cached LUT textures (for diagnostics and tests).
    pub fn cached_luts(&self) -> usize {
        self.style.cached_luts()
    }

    /// Number of cached alpha mask textures (for diagnostics and tests).
    pub fn cached_masks(&self) -> usize {
        self.style.cached_masks()
    }

    /// The texture bind group of an image or solid layer (`None` while an image is not
    /// uploaded).
    fn content_group(&self, layer: &Layer) -> Option<&wgpu::BindGroup> {
        match &layer.content {
            LayerContent::Rendered { key, .. } => {
                self.textures.get(key).map(|cached| &cached.bind_group)
            }
            LayerContent::Image(image) | LayerContent::PremultipliedImage(image) => self
                .textures
                .get(&image.key)
                .map(|cached| &cached.bind_group),
            _ => Some(&self.white.bind_group),
        }
    }

    /// The draw of an image or solid layer: plain, or styled with its LUT and the
    /// passes of its shadow and glow.
    fn plan_layer(
        &mut self,
        layer: &Layer,
        size: [u32; 2],
        push: &mut impl FnMut(&[u8]) -> usize,
        levels: &mut Vec<u32>,
        custom_error: &mut Option<CustomColorError>,
    ) -> Draw {
        let [w, h] = size.map(|v| v as f32);
        let slot = push(bytemuck::bytes_of(&layer_uniforms(layer, w, h)));
        let Some(style) = layer.style.as_deref() else {
            return Draw::Layer { slot };
        };
        let lut = style.lut.as_ref().map(|l| {
            self.style
                .prepare_lut(&self.device, &self.queue, &l.lut, self.frame);
            l.lut.key
        });
        let mask = style.alpha_mask.as_ref().and_then(|m| {
            self.style
                .prepare_mask(&self.device, &self.queue, &m.mask, self.frame)
                .then_some(m.mask.key)
        });
        let custom = style.custom_color.as_ref().and_then(|custom| {
            match self.style.prepare_custom(&self.device, custom) {
                Ok(pipeline) => Some(pipeline),
                Err(error) => {
                    custom_error.get_or_insert(error);
                    None
                }
            }
        });
        let uniforms = style::uniforms(layer, style);
        let style_slot = push(bytemuck::bytes_of(&uniforms));
        let underlay = plan_underlay(layer, style, &uniforms, size, push);
        if let Some(underlay) = &underlay {
            levels.extend(underlay.passes.iter().map(|p| p.blur.factor));
        }
        Draw::Styled {
            slot,
            style_slot,
            lut,
            mask,
            custom,
            underlay,
        }
    }

    /// Draws the shadow and glow of a styled layer onto `target` (the frame's target, or
    /// the texture of the group being drawn): the layer (drawn by `draw_layer`) goes
    /// alone into the offscreen texture, whose alpha is blurred horizontally into a blur
    /// texture and vertically onto `target`.
    fn draw_underlay(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        scratch: &Scratch,
        underlay: &Underlay,
        draw_layer: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) {
        let offset = |slot: usize| [(slot as u64 * UNIFORM_STRIDE) as u32];
        {
            let mut pass = begin_pass(encoder, &view_of(&scratch.layer), wgpu::LoadOp::Load);
            pass.set_pipeline(&self.style.clear);
            pass.set_bind_group(0, &self.white_effect, &offset(underlay.clear));
            pass.draw(0..4, 0..1);
            draw_layer(&mut pass);
        }
        for blur in &underlay.passes {
            let level = self.blur_passes(encoder, scratch, &scratch.layer_group, &blur.blur);
            let mut pass = begin_pass(encoder, target, wgpu::LoadOp::Load);
            pass.set_pipeline(if blur.glow {
                &self.style.glow
            } else {
                &self.style.shadow
            });
            pass.set_bind_group(0, &level.underlay_group, &offset(blur.vertical));
            pass.draw(0..4, 0..1);
        }
    }

    /// Runs the passes of `blur` before its vertical pass on `source` (the effect bind
    /// group of a full resolution texture). Returns the textures holding the result.
    fn blur_passes<'s>(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scratch: &'s Scratch,
        source: &wgpu::BindGroup,
        blur: &BlurPasses,
    ) -> &'s BlurLevel {
        let offset = |slot: usize| [(slot as u64 * UNIFORM_STRIDE) as u32];
        let level = &scratch.levels[&blur.factor];
        let mut input = source;
        if let (Some((slot, bounds)), Some((reduced, reduced_group))) =
            (blur.reduce, &level.reduced)
        {
            let mut pass = begin_pass(encoder, &view_of(reduced), wgpu::LoadOp::Load);
            if scissor(&mut pass, bounds) {
                pass.set_pipeline(&self.effects.reduce);
                pass.set_bind_group(0, source, &offset(slot));
                pass.draw(0..4, 0..1);
            }
            input = reduced_group;
        }
        let mut pass = begin_pass(encoder, &view_of(&level.blurred), wgpu::LoadOp::Load);
        if scissor(&mut pass, blur.bounds) {
            pass.set_pipeline(&self.effects.blur_h);
            pass.set_bind_group(0, input, &offset(blur.horizontal));
            pass.draw(0..4, 0..1);
        }
        level
    }
}

/// Limits `pass` to the pixel rectangle `[x0, y0, x1, y1]`; false when it is empty.
fn scissor(pass: &mut wgpu::RenderPass<'_>, [x0, y0, x1, y1]: [u32; 4]) -> bool {
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
    true
}

fn view_of(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn begin_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("composite"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

fn copy_whole(
    encoder: &mut wgpu::CommandEncoder,
    from: &wgpu::Texture,
    to: &wgpu::Texture,
    size: [u32; 2],
) {
    encoder.copy_texture_to_texture(
        from.as_image_copy(),
        to.as_image_copy(),
        wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
    );
}

/// Shadow and glow under a styled layer.
struct Underlay {
    /// Style block of the layer drawn alone: at full opacity.
    style: usize,
    /// Effect uniforms of the quad that clears the offscreen texture around the layer:
    /// all that the passes read of it.
    clear: usize,
    passes: Vec<UnderlayBlur>,
}

/// One blurred copy of the layer's alpha: a shadow or a glow.
struct UnderlayBlur {
    glow: bool,
    /// Passes from the offscreen layer to a blur texture.
    blur: BlurPasses,
    /// Vertical pass drawn onto the target.
    vertical: usize,
}

/// The passes of a blur before its vertical pass: the box filter that reduces the
/// source (large blurs only) and the horizontal pass.
struct BlurPasses {
    /// Reduction factor of the source (1: full resolution).
    factor: u32,
    /// Box filter pass and the pixels it writes in the reduced copy.
    reduce: Option<(usize, [u32; 4])>,
    /// Horizontal pass and the pixels it writes (in the reduced resolution).
    horizontal: usize,
    bounds: [u32; 4],
}

/// How the vertical pass of a blur reads the horizontal pass's output.
struct BlurSource {
    /// Standard deviation in texels of the (reduced) source.
    sigma: f32,
    /// The vertical pass's `source` uniforms.
    uniforms: [f32; 4],
    /// Pixels of the full resolution source that the passes read.
    reads: [u32; 4],
}

/// Largest standard deviation (in texels) that the blur shader samples completely: it
/// reads 150 texels, three standard deviations, on either side.
const MAX_SIGMA: f32 = 50.0;
/// Largest reduction of a blur's source.
const MAX_REDUCTION: u32 = 64;

/// Standard deviation of a blur of `radius` pixels (about three standard deviations).
fn blur_sigma(radius: f32) -> f32 {
    (radius / 3.0).max(0.5)
}

/// The power of two by which the source of a blur of `sigma` target pixels is reduced
/// so that the blur stays within [`MAX_SIGMA`] texels.
fn reduction(sigma: f32) -> u32 {
    let needed = (sigma / MAX_SIGMA).ceil();
    if needed > 1.0 {
        (needed.min(MAX_REDUCTION as f32) as u32).next_power_of_two()
    } else {
        1
    }
}

/// Plans the passes before the vertical pass of a blur, which draws the target pixels
/// `drawn` and blurs the source by `sigma` target pixels around `p - offset`. Every
/// texel that a later pass reads is written by an earlier one.
fn plan_blur(
    sigma: f32,
    drawn: [u32; 4],
    offset: [f32; 2],
    size: [u32; 2],
    push: &mut impl FnMut(&[u8]) -> usize,
) -> (BlurPasses, BlurSource) {
    let factor = reduction(sigma);
    let f = factor as f32;
    let reduced = size.map(|v| v.div_ceil(factor));
    let [rw, rh] = reduced.map(|v| v as f32);
    let sigma = sigma / f;
    // The texels the shader samples on either side, and one for rounding.
    let taps = (3.0 * sigma.max(0.5)).ceil().min(150.0) + 1.0;
    // The vertical pass samples the horizontal pass's output bilinearly at
    // `(p - offset) / f`: both texels around the first and the last pixel centre.
    let first = |v: u32, o: f32| (v as f32 + 0.5 - o) / f - 0.5;
    let last = |v: u32, o: f32| (v as f32 - 0.5 - o) / f + 1.5;
    let bounds = clip_rect(
        [
            first(drawn[0], offset[0]),
            first(drawn[1], offset[1]) - taps,
            last(drawn[2], offset[0]),
            last(drawn[3], offset[1]) + taps,
        ],
        reduced,
    );
    // The horizontal pass samples texel centres on either side.
    let read = clip_rect(grow_rect(bounds.map(|v| v as f32), taps, 0.0), reduced);
    let (reduce, reads) = if factor > 1 {
        let mut u = rect_uniforms(read, rw, rh);
        u.params[0] = f;
        let reads = clip_rect(read.map(|v| (v * factor) as f32), size);
        (Some((push(bytemuck::bytes_of(&u)), read)), reads)
    } else {
        (None, read)
    };
    let mut horizontal = rect_uniforms(bounds, rw, rh);
    horizontal.params[0] = sigma;
    let passes = BlurPasses {
        factor,
        reduce,
        horizontal: push(bytemuck::bytes_of(&horizontal)),
        bounds,
    };
    let source = BlurSource {
        sigma,
        uniforms: [1.0 / f, rw, rh, 0.0],
        reads,
    };
    (passes, source)
}

/// Effect uniforms drawing the axis-aligned pixel rectangle `[x0, y0, x1, y1]` of a
/// `w` × `h` target.
fn rect_uniforms(rect: [u32; 4], w: f32, h: f32) -> EffectUniforms {
    let [x0, y0, x1, y1] = rect.map(|v| v as f32);
    EffectUniforms {
        m: [x1 - x0, 0.0, 0.0, y1 - y0],
        t: [x0, y0, w, h],
        perspective: [0.0, 0.0, 1.0, 0.0],
        inv_perspective: [0.0, 0.0, 1.0, 0.0],
        shape: [0.0, 0.0, 1.0, 0.0],
        color: [1.0; 4],
        source: [1.0, w, h, 0.0],
        ..EffectUniforms::zeroed()
    }
}

/// The smallest rectangle containing both `a` and `b`.
fn union(a: [u32; 4], b: [u32; 4]) -> [u32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Plans the shadow and glow passes of a styled layer whose style block is `uniforms`
/// (`None` without either, or when the layer is outside the target).
fn plan_underlay(
    layer: &Layer,
    style: &LayerStyle,
    uniforms: &style::StyleUniforms,
    size: [u32; 2],
    push: &mut impl FnMut(&[u8]) -> usize,
) -> Option<Underlay> {
    if !style.has_underlay() || layer.opacity <= 0.0 {
        return None;
    }
    let [w, h] = size.map(|v| v as f32);
    let area = float_bounds(&layer.transform, 1.0);
    let visible = clip_rect(area, size);
    if visible[2] <= visible[0] || visible[3] <= visible[1] {
        return None;
    }
    // (glow, sigma, offset, color, intensity). The shadow follows the layer's alpha,
    // whatever its color; the glow is light and fades out while the layer fades
    // through black or white.
    let shadow = style
        .shadow
        .filter(|s| s.color[3] > 0.0)
        .map(|s| (false, blur_sigma(s.blur), s.offset, s.color, 0.0));
    let glow = style
        .glow
        .map(|g| {
            let mut color = g.color;
            color[3] *= 1.0 - layer.fade[3].clamp(0.0, 1.0);
            (true, blur_sigma(g.radius), [0.0; 2], color, g.intensity)
        })
        .filter(|g| g.3[3] > 0.0 && g.4 > 0.0);
    let opacity = layer.opacity.min(1.0);
    // The layer's pixels are read too (where it hides its shadow and glow).
    let mut reads = visible;
    // The opening the shadow and glow leave out.
    let (knockout, knockout_t) = style
        .knockout
        .and_then(|rect| inverse_uniforms(&unit_rect(&layer.transform, rect)))
        .unwrap_or_default();
    let mut passes = Vec::new();
    for (glow, sigma, offset, color, intensity) in [shadow, glow].into_iter().flatten() {
        // The blurred layer reaches three standard deviations beyond its bounds.
        let reach = (sigma * 3.0).ceil();
        let drawn = grow_rect(area, reach, reach);
        let drawn = clip_rect(
            [
                drawn[0] + offset[0],
                drawn[1] + offset[1],
                drawn[2] + offset[0],
                drawn[3] + offset[1],
            ],
            size,
        );
        if drawn[2] <= drawn[0] || drawn[3] <= drawn[1] {
            continue;
        }
        let (blur, source) = plan_blur(sigma, drawn, offset, size, push);
        reads = union(reads, source.reads);
        let mut vertical = rect_uniforms(drawn, w, h);
        vertical.inv = visible.map(|v| v as f32);
        vertical.params = if glow {
            [source.sigma, intensity, 0.0, opacity]
        } else {
            [source.sigma, offset[0], offset[1], opacity]
        };
        vertical.color = color;
        vertical.source = source.uniforms;
        vertical.knockout = knockout;
        vertical.knockout_t = knockout_t;
        passes.push(UnderlayBlur {
            glow,
            blur,
            vertical: push(bytemuck::bytes_of(&vertical)),
        });
    }
    if passes.is_empty() {
        return None;
    }
    Some(Underlay {
        style: push(bytemuck::bytes_of(&uniforms.opaque())),
        clear: push(bytemuck::bytes_of(&rect_uniforms(reads, w, h))),
        passes,
    })
}

/// The part `[u0, v0, u1, v1]` of `t`'s unit square as a transform of its own.
fn unit_rect(t: &Affine2, [u0, v0, u1, v1]: [f32; 4]) -> Affine2 {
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

/// The inverse of `t` (target pixels to its unit square) as `[a, b, c, d]` and
/// `[tx, ty, width, height]`, with the rectangle's size in pixels. `None` for a
/// degenerate rectangle.
fn inverse_uniforms(t: &Affine2) -> Option<([f32; 4], [f32; 4])> {
    let det = t.a * t.d - t.b * t.c;
    if det.abs() < 1e-6 {
        return None;
    }
    let (ia, ib, ic, id) = (t.d / det, -t.b / det, -t.c / det, t.a / det);
    let itx = -(ia * t.tx + ic * t.ty);
    let ity = -(ib * t.tx + id * t.ty);
    Some(([ia, ib, ic, id], [itx, ity, t.a.hypot(t.b), t.c.hypot(t.d)]))
}

/// Layer uniforms that draw a group's offscreen picture (premultiplied, the size of
/// the target) onto the target with `opacity`.
fn group_uniforms(opacity: f32, w: f32, h: f32) -> LayerUniforms {
    LayerUniforms {
        m: [w, 0.0, 0.0, h],
        t: [0.0, 0.0, w, h],
        perspective: [0.0, 0.0, 1.0, 0.0],
        uv: Layer::FULL_UV,
        tint: [1.0, 1.0, 1.0, opacity.clamp(0.0, 1.0)],
        fade: [0.0; 4],
        flags: [1.0, 0.0, 0.0, 0.0],
    }
}

/// Axis-aligned bounds `[x0, y0, x1, y1]` of `transform`'s rectangle grown by `grow`.
fn float_bounds(transform: &Affine2, grow: f32) -> [f32; 4] {
    let corners = transform.corners();
    let min = |i: usize| corners.iter().map(|c| c[i]).fold(f32::INFINITY, f32::min);
    let max = |i: usize| {
        corners
            .iter()
            .map(|c| c[i])
            .fold(f32::NEG_INFINITY, f32::max)
    };
    [min(0) - grow, min(1) - grow, max(0) + grow, max(1) + grow]
}

fn grow_rect(r: [f32; 4], x: f32, y: f32) -> [f32; 4] {
    [r[0] - x, r[1] - y, r[2] + x, r[3] + y]
}

/// Whole pixels covering `r`, clipped to the target.
fn clip_rect(r: [f32; 4], size: [u32; 2]) -> [u32; 4] {
    let clamp_x = |v: f32| v.clamp(0.0, size[0] as f32) as u32;
    let clamp_y = |v: f32| v.clamp(0.0, size[1] as f32) as u32;
    [
        clamp_x(r[0].floor()),
        clamp_y(r[1].floor()),
        clamp_x(r[2].ceil()),
        clamp_y(r[3].ceil()),
    ]
}

/// Axis-aligned pixel bounds of `transform`'s rectangle grown by `grow`, clipped to
/// the target: `[x0, y0, x1, y1]`.
fn bounds(transform: &Affine2, grow: f32, size: [u32; 2]) -> [u32; 4] {
    let corners = transform.corners();
    let min_x = corners.iter().map(|c| c[0]).fold(f32::INFINITY, f32::min) - grow;
    let min_y = corners.iter().map(|c| c[1]).fold(f32::INFINITY, f32::min) - grow;
    let max_x = corners
        .iter()
        .map(|c| c[0])
        .fold(f32::NEG_INFINITY, f32::max)
        + grow;
    let max_y = corners
        .iter()
        .map(|c| c[1])
        .fold(f32::NEG_INFINITY, f32::max)
        + grow;
    let clamp_x = |v: f32| v.clamp(0.0, size[0] as f32) as u32;
    let clamp_y = |v: f32| v.clamp(0.0, size[1] as f32) as u32;
    [
        clamp_x(min_x.floor()),
        clamp_y(min_y.floor()),
        clamp_x(max_x.ceil()),
        clamp_y(max_y.ceil()),
    ]
}

/// `image` (straight alpha) with premultiplied pixels, keeping its key and serial.
/// Linear filtering of straight texels would mix the arbitrary color of transparent
/// texels into soft or magnified edges.
fn premultiplied_copy(image: &ImageData) -> ImageData {
    let mut rgba = image.rgba.as_ref().clone();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for component in &mut pixel[..3] {
            *component = ((u32::from(*component) * alpha + 127) / 255) as u8;
        }
    }
    ImageData {
        rgba: std::sync::Arc::new(rgba),
        ..image.clone()
    }
}

/// Like [`bounds`] for the unit square mapped by `perspective`; the whole target
/// when a corner cannot be projected.
fn projected_bounds(perspective: crate::Projective2, grow: f32, size: [u32; 2]) -> [u32; 4] {
    let mut rect = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for corner in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
        match perspective.apply(corner) {
            Some([x, y]) if x.is_finite() && y.is_finite() => {
                rect = [
                    rect[0].min(x),
                    rect[1].min(y),
                    rect[2].max(x),
                    rect[3].max(y),
                ];
            }
            _ => return [0, 0, size[0], size[1]],
        }
    }
    clip_rect(grow_rect(rect, grow, grow), size)
}

fn layer_uniforms(layer: &Layer, w: f32, h: f32) -> LayerUniforms {
    let m = layer
        .perspective
        .unwrap_or_else(|| crate::Projective2::affine(layer.transform))
        .0;
    let (tint, premultiplied) = match &layer.content {
        // Straight images are premultiplied when uploaded (see `prepare_image`).
        LayerContent::Image(_)
        | LayerContent::PremultipliedImage(_)
        | LayerContent::Rendered { .. }
        | LayerContent::Composition(_)
        | LayerContent::Exposure(_) => ([1.0, 1.0, 1.0, layer.opacity], 1.0),
        LayerContent::Solid(c) => ([c[0], c[1], c[2], c[3] * layer.opacity], 0.0),
        LayerContent::Effect(_) | LayerContent::Procedural(_) => ([0.0; 4], 0.0),
    };
    LayerUniforms {
        m: [m[0][0], m[1][0], m[0][1], m[1][1]],
        t: [m[0][2], m[1][2], w, h],
        perspective: [m[2][0], m[2][1], m[2][2], 0.0],
        uv: layer.uv,
        tint,
        fade: layer.fade,
        flags: [premultiplied, 0.0, 0.0, 0.0],
    }
}

/// Uniforms shared by all effects: the region quad and its inverse. `None` for a
/// degenerate (zero-size) region.
fn effect_uniforms(
    layer: &Layer,
    ellipse: bool,
    feather: f32,
    w: f32,
    h: f32,
) -> Option<EffectUniforms> {
    let t = &layer.transform;
    let transform = layer
        .perspective
        .unwrap_or_else(|| crate::Projective2::affine(*t));
    let m = transform.0;
    let inverse = transform.inverse()?.0;
    let width = (t.a * t.a + t.b * t.b).sqrt();
    let height = (t.c * t.c + t.d * t.d).sqrt();
    Some(EffectUniforms {
        m: [m[0][0], m[1][0], m[0][1], m[1][1]],
        t: [m[0][2], m[1][2], w, h],
        perspective: [m[2][0], m[2][1], m[2][2], 0.0],
        inv: [inverse[0][0], inverse[1][0], inverse[0][1], inverse[1][1]],
        inv_t: [inverse[0][2], inverse[1][2], width, height],
        inv_perspective: [inverse[2][0], inverse[2][1], inverse[2][2], 0.0],
        shape: [
            if ellipse { 1.0 } else { 0.0 },
            feather.max(0.0),
            layer.opacity,
            0.0,
        ],
        params: [0.0; 4],
        color: [1.0; 4],
        source: [1.0, w, h, 0.0],
        knockout: [0.0; 4],
        knockout_t: [0.0; 4],
        grid: [layer.effect_origin[0], layer.effect_origin[1], 0.0, 0.0],
    })
}
