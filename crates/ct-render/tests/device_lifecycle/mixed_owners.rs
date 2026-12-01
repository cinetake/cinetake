//! Independent offscreen owners exercise the GUI/export boundary. Each order
//! runs in a fresh process so global DX12 state initializes in that order.

use super::*;
use std::process::Command;

const CHILD_ORDER: &str = "CT_RENDER_MIXED_OWNER_CHILD_ORDER";

#[derive(Clone, Copy)]
enum Order {
    ExternalFirst,
    HeadlessFirst,
}

impl Order {
    fn id(self) -> &'static str {
        match self {
            Self::ExternalFirst => "external-first",
            Self::HeadlessFirst => "headless-first",
        }
    }
}

#[test]
fn external_instance_first_keeps_both_owners_pixels_valid() {
    isolated(
        "mixed_owners::external_instance_first_keeps_both_owners_pixels_valid",
        Order::ExternalFirst,
    );
}

#[test]
fn headless_instance_first_keeps_both_owners_pixels_valid() {
    isolated(
        "mixed_owners::headless_instance_first_keeps_both_owners_pixels_valid",
        Order::HeadlessFirst,
    );
}

fn isolated(test: &str, order: Order) {
    if let Some(value) = std::env::var_os(CHILD_ORDER) {
        assert_eq!(value, std::ffi::OsStr::new(order.id()));
        exercise(order);
        eprintln!("mixed-owner lifecycle complete: {}", order.id());
        return;
    }
    // Configure this child only; never mutate this test process's environment.
    // There is one exact test in each child, with no retry or global test lock.
    let result = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(CHILD_ORDER, order.id())
        .output()
        .expect("start the isolated mixed-owner lifecycle test");
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(
        result.status.success(),
        "{} child exited {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        order.id(),
        result.status
    );
    assert!(
        stderr.contains(&format!("mixed-owner lifecycle complete: {}", order.id())),
        "the exact child filter must execute its workload, not zero tests\n{stdout}\n{stderr}"
    );
}

fn exercise(order: Order) {
    let mut first_headless = match order {
        Order::ExternalFirst => None,
        Order::HeadlessFirst => Some(Picture::new(
            headless_device().expect("create the first headless device"),
            [0.0, 1.0, 0.0, 1.0],
        )),
    };
    if let Some(first) = &mut first_headless {
        first.check("headless before external Instance initialization");
    }

    // Keep both the external Instance and its real compositor alive throughout
    // all headless creation/render/drop cycles, as the native editor does.
    let (external_instance, gpu) = external_device();
    let mut external = Picture::new(gpu, [1.0, 0.0, 0.0, 1.0]);
    external.check("external before headless churn");
    if let Some(first) = &mut first_headless {
        first.check("headless after external Instance initialization");
    }
    for cycle in 0..8 {
        let mut export = Picture::new(
            headless_device().expect("create an independent export device"),
            if cycle % 2 == 0 {
                [1.0, 1.0, 0.0, 1.0]
            } else {
                [0.0, 1.0, 1.0, 1.0]
            },
        );
        external.check("external while export device is alive");
        export.check("export while external compositor is alive");
        if let Some(first) = &mut first_headless {
            first.check("original headless device during export churn");
        }
        drop(export);
        external.check("external after export device destruction");
    }
    drop(first_headless);
    external.check("external after all headless device owners are released");
    drop(external);
    drop(external_instance);
}

fn external_device() -> (wgpu::Instance, GpuContext) {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::from_env().unwrap_or({
        if cfg!(windows) {
            wgpu::Backends::DX12
        } else {
            wgpu::Backends::PRIMARY
        }
    });
    #[cfg(windows)]
    {
        // Match the GUI's DirectComposition choice, without creating a surface.
        descriptor.backend_options.dx12.presentation_system =
            wgpu::Dx12SwapchainKind::DxgiFromVisual.with_env();
    }
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .or_else(|_| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            force_fallback_adapter: true,
            ..Default::default()
        }))
    })
    .expect("create the independent GUI-like adapter");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("mixed-owner external device"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .expect("create the independent GUI-like device");
    (instance, GpuContext { device, queue })
}

struct Picture {
    gpu: GpuContext,
    compositor: Compositor,
    target: RenderTarget,
    scene: Scene,
    foreground: [u8; 4],
}

impl Picture {
    fn new(gpu: GpuContext, color: [f32; 4]) -> Self {
        Self {
            compositor: Compositor::new(&gpu.device, &gpu.queue),
            target: RenderTarget::new(&gpu.device, [8, 8]),
            gpu,
            scene: Scene {
                size: [8, 8],
                background: [0.0, 0.0, 1.0, 1.0],
                layers: vec![Layer::new(
                    LayerContent::Solid(color),
                    Affine2::rect([4.0, 4.0], [4.0, 4.0], 0.0),
                )],
            },
            foreground: color.map(|value| (value * 255.0) as u8),
        }
    }

    fn check(&mut self, phase: &str) {
        self.compositor.render(&self.scene, &self.target);
        let pixels = self.target.read_rgba(&self.gpu.device, &self.gpu.queue);
        assert_eq!(pixels.len(), 8 * 8 * 4);
        for (index, actual) in pixels.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (index % 8, index / 8);
            let expected = if (2..6).contains(&x) && (2..6).contains(&y) {
                self.foreground
            } else {
                [0, 0, 255, 255]
            };
            assert_eq!(*actual, expected, "{phase}, pixel ({x}, {y})");
        }
    }
}
