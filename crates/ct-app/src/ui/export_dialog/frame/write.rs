//! PNG staging is published only after a complete, uncancelled render and encode.

use super::FrameTask;
use crate::export_presets::validate_destination;
use ct_engine::background_masks::BackgroundMasks;
use ct_engine::export::{OutputFit, render_frame_with_masks};
use image::ImageEncoder;
use std::sync::atomic::{AtomicBool, Ordering};

impl FrameTask {
    /// Without masks: a visible clip that removes its background refuses the frame.
    pub(crate) fn write(self, cancel: &AtomicBool) -> Result<(), String> {
        self.write_with_masks(cancel, &BackgroundMasks::none())
    }

    pub(crate) fn write_with_masks(
        self,
        cancel: &AtomicBool,
        background_masks: &BackgroundMasks,
    ) -> Result<(), String> {
        self.write_with(cancel, |task, cancel| {
            render_frame_with_masks(
                &task.project,
                task.time,
                task.size,
                OutputFit::Contain,
                None,
                cancel,
                background_masks,
            )
            .map_err(crate::export_presets::localized_export_error)
        })
    }

    fn write_with(
        self,
        cancel: &AtomicBool,
        render: impl FnOnce(&Self, &AtomicBool) -> Result<Vec<u8>, String>,
    ) -> Result<(), String> {
        validate_destination(&self.project, self.project_path.as_deref(), &self.path)
            .map_err(|e| e.localized())?;
        check_cancel(cancel)?;
        let mut rgba = render(&self, cancel)?;
        // Rendered frames are premultiplied; PNG stores straight alpha, so partly
        // transparent pixels would otherwise come out too dark.
        if rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] < 255) {
            ct_media::unpremultiply(&mut rgba);
        }
        check_cancel(cancel)?;
        let parent = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut staging = tempfile::Builder::new()
            .prefix(".ct-frame-")
            .suffix(".png")
            .tempfile_in(parent)
            .map_err(|e| e.to_string())?;
        image::codecs::png::PngEncoder::new(staging.as_file_mut())
            .write_image(
                &rgba,
                self.size[0],
                self.size[1],
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| e.to_string())?;
        staging.as_file().sync_all().map_err(|e| e.to_string())?;
        check_cancel(cancel)?;
        staging
            .persist_noclobber(&self.path)
            .map_err(|e| e.error.to_string())?;
        Ok(())
    }
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err(ct_i18n::tr("batch-cancelled"))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
