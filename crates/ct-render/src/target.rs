//! Offscreen render targets and pixel readback.

use crate::FORMAT;

pub struct RenderTarget {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub size: [u32; 2],
}

impl RenderTarget {
    pub fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let size = [size[0].max(1), size[1].max(1)];
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("composite target"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            texture,
            view,
            size,
        }
    }

    /// Copies the target to the CPU as tightly packed RGBA8 (premultiplied alpha).
    /// Panics when the readback fails; product paths use [`Self::try_read_rgba`].
    pub fn read_rgba(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<u8> {
        self.try_read_rgba(device, queue)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    /// Like [`Self::read_rgba`], but a failed poll or buffer mapping (for example
    /// after a device loss or driver reset) is returned instead of panicking.
    pub fn try_read_rgba(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Vec<u8>, ReadbackError> {
        // A lost device makes the readback buffer invalid, and mapping it would
        // reach wgpu's default error handler, which panics. Capture those errors.
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let result = self.read_unscoped(device, queue);
        let memory = pollster::block_on(memory.pop());
        let validation = pollster::block_on(validation.pop());
        match (result, memory.or(validation)) {
            (Ok(rgba), None) => Ok(rgba),
            (Err(error), _) => Err(error),
            (Ok(_), Some(error)) => Err(ReadbackError(error.to_string())),
        }
    }

    fn read_unscoped(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Vec<u8>, ReadbackError> {
        let [w, h] = self.size;
        let unpadded = w as usize * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
        let padded = unpadded.div_ceil(align) * align;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded * h as usize) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("readback"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = tx.send(result);
        });
        let polled = device.poll(wgpu::PollType::wait_indefinitely());
        // A waiting poll runs the callback; never block forever when it did not.
        rx.recv_timeout(std::time::Duration::from_secs(5))
            .map_err(|_| match polled {
                Err(error) => ReadbackError(format!("poll: {error}")),
                Ok(_) => ReadbackError("the mapping callback did not run".into()),
            })?
            .map_err(|error| ReadbackError(format!("mapping: {error}")))?;
        let data = buffer
            .get_mapped_range(..)
            .map_err(|error| ReadbackError(format!("mapped range: {error}")))?;
        let mut out = Vec::with_capacity(unpadded * h as usize);
        for row in 0..h as usize {
            out.extend_from_slice(&data[row * padded..row * padded + unpadded]);
        }
        drop(data);
        buffer.unmap();
        Ok(out)
    }
}

/// A GPU-to-CPU copy that could not complete.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("GPU readback failed: {0}")]
pub struct ReadbackError(String);
