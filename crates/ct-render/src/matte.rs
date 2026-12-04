//! Offscreen compositions and canvas-space alpha/luminance mattes, entirely on GPU.

use crate::{Affine2, Compositor, FORMAT, ImageData, Layer, LayerContent, RenderTarget, Scene};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatteMode {
    Alpha,
    AlphaInverted,
    Luma,
    LumaInverted,
}

#[derive(Debug, Clone)]
pub struct LayerMatte {
    pub layers: Vec<Layer>,
    pub mode: MatteMode,
    /// Region effects interpolate their rendered result with this original backdrop.
    pub backdrop: Option<Box<Scene>>,
}

pub(crate) struct SceneRenderer {
    compositor: Compositor,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    exposure: Option<crate::exposure::ExposureRenderer>,
}

impl SceneRenderer {
    pub(crate) fn retained_texture_bytes(&self) -> u64 {
        self.compositor.retained_texture_bytes()
    }

    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("matte layout"),
            entries: &[
                texture(0),
                texture(1),
                texture(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("matte"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/matte.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("matte"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("matte"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            compositor: Compositor::new(device, queue),
            pipeline,
            layout,
            exposure: None,
        }
    }

    pub(crate) fn clear_custom_color_cache(&mut self) {
        self.compositor.clear_custom_color_cache();
    }

    /// Releases the inner compositor's textures; the matte, exposure and compositor
    /// pipelines stay ready. Matte and exposure targets are per frame already.
    pub(crate) fn release_textures(&mut self) {
        self.compositor.release_textures();
    }

    fn render_into(
        &mut self,
        scene: &Scene,
        target: &RenderTarget,
        error: &mut Option<crate::CustomColorError>,
    ) {
        if let Err(failure) = self.compositor.render_checked(scene, target) {
            error.get_or_insert(failure);
        }
    }

    pub(crate) fn prepare(
        &mut self,
        scene: &Scene,
        size: [u32; 2],
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        error: &mut Option<crate::CustomColorError>,
    ) -> Scene {
        let mut prepared = scene.clone();
        for layer in &mut prepared.layers {
            if let LayerContent::Composition(inner) = &layer.content {
                let target = RenderTarget::new(device, inner.size);
                self.render_into(inner, &target, error);
                layer.content = LayerContent::Rendered {
                    key: ImageData::next_serial() | (1 << 63),
                    texture: target.texture,
                };
            }
            if let LayerContent::Exposure(exposure) = &layer.content {
                // Distinct per-sample pictures each render once; a center-only
                // exposure renders its one shared picture once.
                let rendered: Vec<RenderTarget> = exposure
                    .sources()
                    .map(|scene| {
                        let target = RenderTarget::new(device, scene.size);
                        self.render_into(scene, &target, error);
                        target
                    })
                    .collect();
                let distinct = exposure.samples.len() == crate::EXPOSURE_SAMPLES - 1;
                let sources: [&RenderTarget; crate::EXPOSURE_SAMPLES] =
                    std::array::from_fn(|index| {
                        let slot = match index {
                            _ if !distinct => 0,
                            4 => 0,
                            i if i < 4 => i + 1,
                            i => i,
                        };
                        &rendered[slot]
                    });
                let target = RenderTarget::new(device, exposure.size);
                self.exposure
                    .get_or_insert_with(|| crate::exposure::ExposureRenderer::new(device))
                    .render(device, queue, sources, &target, &exposure.transforms);
                layer.content = LayerContent::Rendered {
                    key: ImageData::next_serial() | (1 << 63),
                    texture: target.texture,
                };
            }
            let Some(matte) = layer.matte.take() else {
                continue;
            };
            let group = layer.group.take();
            let target = RenderTarget::new(device, size);
            let source = RenderTarget::new(device, size);
            let mask = RenderTarget::new(device, size);
            let backdrop = matte.backdrop.as_ref().map(|scene| {
                let target = RenderTarget::new(device, size);
                self.render_into(scene, &target, error);
                target
            });
            self.render_into(
                &Scene {
                    size: scene.size,
                    background: [0.0; 4],
                    layers: vec![layer.clone()],
                },
                &source,
                error,
            );
            self.render_into(
                &Scene {
                    size: scene.size,
                    background: [0.0; 4],
                    layers: matte.layers,
                },
                &mask,
                error,
            );
            let params = [
                match matte.mode {
                    MatteMode::Alpha => 0u32,
                    MatteMode::AlphaInverted => 1,
                    MatteMode::Luma => 2,
                    MatteMode::LumaInverted => 3,
                },
                u32::from(backdrop.is_some()),
                0,
                0,
            ];
            use wgpu::util::DeviceExt;
            let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("matte mode"),
                contents: bytemuck::cast_slice(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("matte"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&source.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&mask.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(
                            backdrop
                                .as_ref()
                                .map_or(&source.view, |target| &target.view),
                        ),
                    },
                ],
            });
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("matte"),
            });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("matte"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &bind, &[]);
                pass.draw(0..4, 0..1);
            }
            queue.submit([encoder.finish()]);
            *layer = Layer::new(
                LayerContent::Rendered {
                    key: ImageData::next_serial() | (1 << 63),
                    texture: target.texture,
                },
                Affine2::rect(
                    [scene.size[0] as f32 / 2.0, scene.size[1] as f32 / 2.0],
                    scene.size.map(|v| v as f32),
                    0.0,
                ),
            );
            layer.group = group;
            layer.replace = backdrop.is_some();
        }
        prepared
    }
}
