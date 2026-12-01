use super::*;
use ct_render::{GpuContext, wgpu};

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    struct Wake(std::thread::Thread);
    impl std::task::Wake for Wake {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::task::Waker::from(Arc::new(Wake(std::thread::current())));
    let mut context = std::task::Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            std::task::Poll::Ready(value) => return value,
            std::task::Poll::Pending => std::thread::park(),
        }
    }
}

fn limited_device() -> GpuContext {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if wgpu::Backends::from_env().is_none() {
        descriptor.backends = if cfg!(windows) {
            wgpu::Backends::DX12
        } else {
            wgpu::Backends::PRIMARY
        };
    }
    let instance = wgpu::Instance::new(descriptor);
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .or_else(|_| {
            block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                force_fallback_adapter: true,
                ..Default::default()
            }))
        })
        .unwrap();
    let mut limits = wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());
    limits.max_texture_dimension_2d = 4096;
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("camera matte 4096 edge regression"),
        required_limits: limits,
        ..Default::default()
    }))
    .unwrap();
    assert_eq!(device.limits().max_texture_dimension_2d, 4096);
    GpuContext { device, queue }
}

#[test]
fn media_matte_camera_respects_the_actual_gpu_edge_limit() {
    let mut fixture = fixture_sized([5120, 1280]);
    fixture.project.settings.canvas = [256, 64];
    let media = fixture.project.media[0].id;
    let clip = &mut fixture.project.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Color([255; 4]);
    clip.effects.matte = Some(ct_model::matte::Matte {
        source: ct_model::matte::MatteSource::Media(media),
        mode: ct_model::matte::MatteMode::Luma,
    });
    let gpu = limited_device();
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let actual =
        ct_engine::export::render_frame(&fixture.project, Time::ZERO, [256, 64], Some(&gpu))
            .unwrap();
    assert!(
        block_on(scope.pop()).is_none(),
        "a camera must not upload a 5120-wide matte to a 4096-limited device"
    );
    assert!(actual.as_chunks::<4>().0.iter().any(|pixel| pixel[0] > 160));
    assert!(actual.as_chunks::<4>().0.iter().any(|pixel| pixel[0] < 96));
    // The editor's cache and newly created child caches inherit the same device
    // constraint, including an overview whose own root camera is bypassed.
    let child = fixture.project.timeline.clone();
    fixture.project.timeline = ct_model::Timeline::with_tracks(1);
    fixture
        .project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Group(Box::new(ct_model::Group::new(child))),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut cache = SceneCache::new();
    cache.set_max_texture_dimension(4096);
    let scene = ct_engine::composition::build_scene_with_options(
        &fixture.project,
        Time::ZERO,
        1.0,
        &mut cache,
        |_| None,
        ct_engine::composition::SceneOptions {
            bypass_current_camera: true,
            ..Default::default()
        },
    );
    let mut images = Vec::new();
    super::matte_cache::images(&scene.layers, &mut images);
    assert_eq!(images.len(), 1);
    assert_eq!((images[0].0, images[0].1), (4096, 1024));
    let target = RenderTarget::new(&gpu.device, [256, 64]);
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    renderer.render(&scene, &target);
    assert_eq!(target.read_rgba(&gpu.device, &gpu.queue), actual);
    assert!(block_on(scope.pop()).is_none());
}
