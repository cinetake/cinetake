//! Renders the composition with the GPU compositor into a texture the UI can show.

use ct_render::{Compositor, GpuContext, RenderTarget, Scene};
use eframe::egui_wgpu::{RenderState, wgpu};

pub struct CanvasRenderer {
    render_state: RenderState,
    compositor: Compositor,
    target: Option<RenderTarget>,
    texture: Option<egui::TextureId>,
    custom_color_error: Option<String>,
}

impl CanvasRenderer {
    pub fn new(render_state: RenderState) -> Self {
        let compositor = Compositor::new(&render_state.device, &render_state.queue);
        Self {
            render_state,
            compositor,
            target: None,
            texture: None,
            custom_color_error: None,
        }
    }

    /// The UI's wgpu device, for offscreen work such as exporting a frame.
    pub fn gpu_context(&self) -> GpuContext {
        GpuContext {
            device: self.render_state.device.clone(),
            queue: self.render_state.queue.clone(),
        }
    }

    /// A separate preview target on the same device, with its own texture lifetime.
    pub fn fork(&self) -> Self {
        Self::new(self.render_state.clone())
    }

    pub(crate) fn custom_color_error(&self) -> Option<&str> {
        self.custom_color_error.as_deref()
    }

    pub(crate) fn clear_custom_color_cache(&mut self) {
        self.compositor.clear_custom_color_cache();
    }

    pub(crate) fn texture(&self) -> Option<(egui::TextureId, [u32; 2])> {
        Some((self.texture?, self.target.as_ref()?.size))
    }

    /// Renders `scene` (already scaled to its target size) and returns the texture.
    pub fn render(&mut self, scene: &Scene) -> egui::TextureId {
        let limit = self.render_state.device.limits().max_texture_dimension_2d;
        let bounded = within_device_limit(scene, limit);
        let scene: &Scene = &bounded;
        let size = scene.size;
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            let target = RenderTarget::new(&self.render_state.device, size);
            let mut renderer = self.render_state.renderer.write();
            match self.texture {
                Some(id) => renderer.update_egui_texture_from_wgpu_texture(
                    &self.render_state.device,
                    &target.view,
                    wgpu::FilterMode::Linear,
                    id,
                ),
                None => {
                    self.texture = Some(renderer.register_native_texture(
                        &self.render_state.device,
                        &target.view,
                        wgpu::FilterMode::Linear,
                    ));
                }
            }
            self.target = Some(target);
        }
        let target = self.target.as_ref().expect("created above");
        self.custom_color_error = self
            .compositor
            .render_checked(scene, target)
            .err()
            .map(|error| error.to_string());
        self.texture.expect("registered above")
    }
}

/// `scene` with every nested group raster within the device's texture limit. Group
/// caps compound across nesting levels and the preview scale, and an oversized
/// texture would abort the editor (export applies the same bound).
fn within_device_limit(scene: &Scene, limit: u32) -> std::borrow::Cow<'_, Scene> {
    if ct_engine::export::rasters_fit(scene, limit) {
        std::borrow::Cow::Borrowed(scene)
    } else {
        let mut scene = scene.clone();
        ct_engine::export::constrain_rasters(&mut scene, limit);
        std::borrow::Cow::Owned(scene)
    }
}

impl Drop for CanvasRenderer {
    fn drop(&mut self) {
        if let Some(id) = self.texture.take() {
            self.render_state.renderer.write().free_texture(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Clip, ClipSource, Group, Project, Time};
    use ct_render::LayerContent;
    use std::borrow::Cow;

    fn largest_raster(scene: &Scene) -> u32 {
        scene
            .layers
            .iter()
            .filter_map(|layer| match &layer.content {
                LayerContent::Composition(inner) => {
                    Some(inner.size[0].max(inner.size[1]).max(largest_raster(inner)))
                }
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn preview_scenes_with_nested_enlarged_groups_fit_the_device_limit() {
        let clip = |source, scale| {
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                source,
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = scale;
            clip
        };
        let group = |timeline| {
            ClipSource::Group(Box::new(Group {
                timeline,
                canvas: None,
            }))
        };
        let mut project = Project::default();
        project.settings.canvas = [1920, 1080];
        let mut inner = project.timeline.clone();
        inner
            .insert_clip(0, clip(ClipSource::Color([255; 4]), 1.0))
            .unwrap();
        let mut middle = project.timeline.clone();
        middle.insert_clip(0, clip(group(inner), 2.2)).unwrap();
        project
            .timeline
            .insert_clip(0, clip(group(middle), 2.2))
            .unwrap();
        // The fullscreen preview path: pixel scale 1, then the target size.
        let scene = ct_engine::composition::build_scene(
            &project,
            Time::ZERO,
            1.0,
            &mut ct_engine::scene_cache::SceneCache::new(),
            |_| None,
        );
        let scene = ct_engine::composition::scale_scene(scene, [1920, 1080]);
        assert!(largest_raster(&scene) > 8192, "fixture exceeds the limit");
        let bounded = within_device_limit(&scene, 8192);
        assert!(matches!(bounded, Cow::Owned(_)));
        assert!(largest_raster(&bounded) <= 8192);
        assert_eq!(bounded.size, scene.size);
        // Ordinary scenes are rendered as they are, without a copy.
        let plain = ct_engine::composition::build_scene(
            &Project::default(),
            Time::ZERO,
            1.0,
            &mut ct_engine::scene_cache::SceneCache::new(),
            |_| None,
        );
        assert!(matches!(
            within_device_limit(&plain, 8192),
            Cow::Borrowed(_)
        ));
    }
}
