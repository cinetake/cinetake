//! GPU device handles and a helper to create a headless device (export, tests).

#[derive(Clone)]
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

#[derive(Debug, thiserror::Error)]
pub enum HeadlessError {
    #[error("no suitable GPU adapter: {0}")]
    Adapter(String),
    #[error("could not create a GPU device: {0}")]
    Device(String),
}

/// Creates a device without a window, preferring a hardware adapter and falling back to
/// a software one (WARP / lavapipe) so tests and exports also work on servers.
pub fn headless_device() -> Result<GpuContext, HeadlessError> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    if wgpu::Backends::from_env().is_none() {
        desc.backends = if cfg!(windows) {
            wgpu::Backends::DX12
        } else {
            wgpu::Backends::PRIMARY
        };
    }
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        ..Default::default()
    }))
    .or_else(|_| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::None,
            force_fallback_adapter: true,
            compatible_surface: None,
            ..Default::default()
        }))
    })
    .map_err(|e| HeadlessError::Adapter(e.to_string()))?;
    log::info!("headless GPU: {}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("ct-render headless"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .map_err(|e| HeadlessError::Device(e.to_string()))?;
    Ok(GpuContext { device, queue })
}
