//! Exercises overlapping headless-device lifetimes and the D3 texture/sampler
//! binding shape used by the compositor's identity LUT. Every device must still
//! produce its own pixels; there is no retry or serialization around GPU work.

use std::sync::{Arc, Barrier};

use ct_render::{
    Affine2, Compositor, GpuContext, Layer, LayerContent, RenderTarget, Scene, headless_device,
    wgpu,
};

#[path = "device_lifecycle/mixed_owners.rs"]
mod mixed_owners;

const THREADS: usize = 8;
const DEVICE_CYCLES: usize = 8;
const BINDINGS_PER_DEVICE: usize = 32;

fn available_gpu() -> Option<GpuContext> {
    match headless_device() {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("skipping GPU test: {error}");
            None
        }
    }
}

#[test]
fn two_live_headless_devices_keep_the_first_lut_binding_valid() {
    let Some(first) = available_gpu() else { return };
    let first_probe = LutProbe::new(&first, [31, 97, 181, 255]);
    first_probe.draw_and_check(&first);

    // Instance/adapter creation for B happens while A owns a live descriptor heap.
    let second = headless_device().expect("second device after a successful first request");
    let second_probe = LutProbe::new(&second, [191, 67, 23, 255]);
    first_probe.draw_and_check(&first);
    second_probe.draw_and_check(&second);
    drop(second_probe);
    drop(second);

    // Dropping another independent context must not invalidate A's CPU handles.
    first_probe.draw_and_check(&first);
}

#[test]
fn concurrent_device_creation_and_drop_preserve_lut_descriptor_heaps() {
    let Some(probe) = available_gpu() else { return };
    drop(probe);
    let start = Arc::new(Barrier::new(THREADS));
    std::thread::scope(|scope| {
        let mut workers = Vec::with_capacity(THREADS);
        for worker in 0..THREADS {
            let start = Arc::clone(&start);
            workers.push(scope.spawn(move || {
                // This is the only barrier: a later Rust failure cannot strand
                // surviving threads waiting for the failed worker's next cycle.
                start.wait();
                for cycle in 0..DEVICE_CYCLES {
                    let gpu = headless_device()
                        .unwrap_or_else(|error| panic!("worker {worker}, cycle {cycle}: {error}"));
                    eprintln!("device lifecycle worker={worker} cycle={cycle} created");
                    let expected = [
                        23 + worker as u8 * 23,
                        29 + cycle as u8 * 23,
                        211 - worker as u8 * 17,
                        255,
                    ];
                    let probe = LutProbe::new(&gpu, expected);
                    for _ in 0..BINDINGS_PER_DEVICE {
                        // Each call constructs a fresh sampler-index SRV inside
                        // wgpu's per-layout CPU heap, then submits it for drawing.
                        probe.draw(&gpu);
                    }
                    probe.check(&gpu);
                    drop(probe);
                    drop(gpu);
                    eprintln!("device lifecycle worker={worker} cycle={cycle} dropped");
                }
            }));
        }
        for worker in workers {
            worker.join().expect("GPU lifecycle worker completed");
        }
    });
}

#[test]
fn concurrent_compositor_churn_preserves_pipeline_and_descriptor_lifetimes() {
    let Some(probe) = available_gpu() else { return };
    drop(probe);
    let start = Arc::new(Barrier::new(THREADS));
    std::thread::scope(|scope| {
        let mut workers = Vec::with_capacity(THREADS);
        for worker in 0..THREADS {
            let start = Arc::clone(&start);
            workers.push(scope.spawn(move || {
                start.wait();
                for cycle in 0..4_usize {
                    let gpu = headless_device().unwrap_or_else(|error| {
                        panic!("compositor worker {worker}, cycle {cycle}: {error}")
                    });
                    for iteration in 0..4 {
                        eprintln!(
                            "compositor lifecycle worker={worker} cycle={cycle} iteration={iteration} creating"
                        );
                        // Recreate all real compositor layouts and pipelines on
                        // the retained device, while other workers may drop theirs.
                        let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
                        let target = RenderTarget::new(&gpu.device, [8, 8]);
                        let foreground = if (worker + iteration).is_multiple_of(2) {
                            [1.0, 0.0, 0.0, 1.0]
                        } else {
                            [0.0, 1.0, 0.0, 1.0]
                        };
                        let background = if cycle.is_multiple_of(2) {
                            [0.0, 0.0, 1.0, 1.0]
                        } else {
                            [0.0, 0.0, 0.0, 1.0]
                        };
                        let scene = Scene {
                            size: [8, 8],
                            background,
                            layers: vec![Layer::new(
                                LayerContent::Solid(foreground),
                                Affine2::rect([4.0, 4.0], [4.0, 4.0], 0.0),
                            )],
                        };
                        compositor.render(&scene, &target);
                        let actual = target.read_rgba(&gpu.device, &gpu.queue);
                        assert_eq!(actual.len(), 8 * 8 * 4);
                        for (index, pixel) in actual.as_chunks::<4>().0.iter().enumerate() {
                            let x = index % 8;
                            let y = index / 8;
                            let color = if (2..6).contains(&x) && (2..6).contains(&y) {
                                foreground
                            } else {
                                background
                            };
                            let expected = color.map(|component| (component * 255.0) as u8);
                            assert_eq!(
                                *pixel, expected,
                                "worker={worker}, cycle={cycle}, iteration={iteration}, pixel=({x},{y})"
                            );
                        }
                        drop(target);
                        drop(compositor);
                        eprintln!(
                            "compositor lifecycle worker={worker} cycle={cycle} iteration={iteration} dropped"
                        );
                    }
                    drop(gpu);
                }
            }));
        }
        for worker in workers {
            worker
                .join()
                .expect("compositor lifecycle worker completed");
        }
    });
}

struct LutProbe {
    // Keep the texture and view alive explicitly, like StyleRenderer::create_lut.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    target: RenderTarget,
    expected: [u8; 4],
}

impl LutProbe {
    fn new(gpu: &GpuContext, expected: [u8; 4]) -> Self {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lifecycle LUT layout"),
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lifecycle LUT sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lifecycle 2x2x2 LUT"),
            size: wgpu::Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 2,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        gpu.queue.write_texture(
            texture.as_image_copy(),
            &expected.repeat(8),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: Some(2),
            },
            texture.size(),
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lifecycle LUT sample"),
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var image: texture_3d<f32>;
                 @group(0) @binding(1) var image_sampler: sampler;
                 @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                     let positions = array<vec2<f32>, 3>(
                         vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
                     return vec4(positions[i], 0.0, 1.0);
                 }
                 @fragment fn fs() -> @location(0) vec4<f32> {
                     return textureSample(image, image_sampler, vec3(0.5));
                 }"
                .into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lifecycle LUT pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lifecycle LUT pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: ct_render::FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            _texture: texture,
            view,
            sampler,
            layout,
            pipeline,
            target: RenderTarget::new(device, [4, 4]),
            expected,
        }
    }

    fn draw(&self, gpu: &GpuContext) {
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lifecycle LUT"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&self.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lifecycle LUT draw"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([encoder.finish()]);
    }

    fn check(&self, gpu: &GpuContext) {
        let actual = self.target.read_rgba(&gpu.device, &gpu.queue);
        assert_eq!(actual.len(), 4 * 4 * 4);
        for pixel in actual.as_chunks::<4>().0 {
            assert_eq!(
                *pixel, self.expected,
                "LUT data must remain local to its device"
            );
        }
    }

    fn draw_and_check(&self, gpu: &GpuContext) {
        self.draw(gpu);
        self.check(gpu);
    }
}
