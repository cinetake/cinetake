//! The pipeline for procedural layers (gradients and animated patterns).
//!
//! They sample no texture, so they have a bind group of their own over the
//! compositor's uniform buffer.

use bytemuck::{Pod, Zeroable};

use crate::compositor::create_pipeline;
use crate::{Layer, Procedural, ProceduralKind};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ProceduralUniforms {
    m: [f32; 4],
    t: [f32; 4],
    uv: [f32; 4],
    c0: [f32; 4],
    c1: [f32; 4],
    c2: [f32; 4],
    fade: [f32; 4],
    params: [f32; 4],
    extra: [f32; 4],
}

pub(crate) struct ProceduralPipeline {
    layout: wgpu::BindGroupLayout,
    pub pipeline: wgpu::RenderPipeline,
    pub bind_group: wgpu::BindGroup,
}

impl ProceduralPipeline {
    pub fn new(device: &wgpu::Device, uniforms: &wgpu::Buffer) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("procedural"),
            source: wgpu::ShaderSource::Wgsl(include_str!("procedural.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("procedural"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<ProceduralUniforms>() as u64,
                    ),
                },
                count: None,
            }],
        });
        let pipeline = create_pipeline(
            device,
            &layout,
            &shader,
            "fs_main",
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let bind_group = Self::bind_group(device, &layout, uniforms);
        Self {
            layout,
            pipeline,
            bind_group,
        }
    }

    fn bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("procedural"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniforms,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<ProceduralUniforms>() as u64),
                }),
            }],
        })
    }

    /// Binds the (re-created) uniform buffer.
    pub fn rebind(&mut self, device: &wgpu::Device, uniforms: &wgpu::Buffer) {
        self.bind_group = Self::bind_group(device, &self.layout, uniforms);
    }
}

fn kind_index(kind: ProceduralKind) -> f32 {
    match kind {
        ProceduralKind::Gradient => 0.0,
        ProceduralKind::Radial => 1.0,
        ProceduralKind::Flow => 2.0,
        ProceduralKind::Waves => 3.0,
        ProceduralKind::Stripes => 4.0,
        ProceduralKind::Bokeh => 5.0,
    }
}

/// Uniforms for drawing `content` on `layer` into a `w × h` target.
pub(crate) fn uniforms(layer: &Layer, content: &Procedural, w: f32, h: f32) -> ProceduralUniforms {
    let t = &layer.transform;
    let [u0, v0, u1, v1] = layer.uv;
    // The quad shows the `uv` part of the layer: the whole layer is larger by its
    // inverse.
    let full_w = t.a.hypot(t.b) / (u1 - u0).abs().max(1e-6);
    let full_h = t.c.hypot(t.d) / (v1 - v0).abs().max(1e-6);
    let [c0, c1, c2] = content.colors;
    ProceduralUniforms {
        m: [t.a, t.b, t.c, t.d],
        t: [t.tx, t.ty, w, h],
        uv: layer.uv,
        c0,
        c1,
        c2,
        fade: layer.fade,
        params: [
            kind_index(content.kind),
            // Time only matters through the phase: speed 0 is a still image.
            content.time * content.speed,
            content.scale,
            content.angle.to_radians(),
        ],
        extra: [
            full_w / full_h.max(1e-6),
            layer.opacity,
            1.0 / full_h.max(1.0),
            0.0,
        ],
    }
}
