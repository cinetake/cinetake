//! One requested paused picture, using the application's shared audio analysis.
use super::*;
use crate::composition_levels::{Stamp as AudioStamp, Status};
use ct_engine::composition::{SceneOptions, build_scene_with_options, scale_scene};
use ct_engine::scene_cache::SceneCache;
use ct_model::Time;

#[derive(Clone, Copy)]
pub(super) struct Request {
    time: Time,
    audio: AudioStamp,
    waiting: bool,
}

impl Draft {
    pub(super) fn request_preview(&mut self, app: &mut EditorApp) {
        self.invalidate_preview();
        app.sync_composition_levels();
        self.request = Some(Request {
            time: app.shown_time(),
            audio: app.composition_levels.stamp(),
            waiting: false,
        });
    }

    /// Draw contributes demand to the normal UI pass. The application submits it
    /// once in end_frame; this review never creates or joins an analysis worker.
    pub(super) fn update_preview(&mut self, app: &mut EditorApp, ctx: &Context) {
        let Some(mut request) = self.request else {
            return;
        };
        app.sync_composition_levels();
        if request.audio != app.composition_levels.stamp() {
            request.audio = app.composition_levels.stamp();
            self.audio_status = None;
            self.request = Some(request);
        }
        // Ready observations need no repeated rendering. Failed workers remain
        // observable because their existing Retry keeps the same generation.
        if self.preview.is_some()
            && !request.waiting
            && self
                .audio_status
                .as_ref()
                .is_some_and(|status| !matches!(status, Status::Pending | Status::Failed(_)))
        {
            return;
        }
        let Some(renderer) = &app.canvas_renderer else {
            self.request = None;
            self.error = Some(tr("canvas-no-gpu"));
            return;
        };
        let time = request.time;
        let Some(clip) = app.project().timeline.clip(self.stamp.clip) else {
            self.request = None;
            return;
        };
        if !supports(clip)
            || time.0 < clip.start.0
            || i128::from(time.0) >= i128::from(clip.start.0) + i128::from(clip.duration.0)
            || app.player.is_playing()
            || app.shown_time() != time
            || app.player.position() != time
            || app.player.frame(clip.id).is_none()
        {
            self.request = None;
            self.error = Some(tr("custom-color-pause"));
            return;
        }
        let mut project = app.project().clone();
        let Some(mut effect) = self.effect.clone() else {
            self.request = None;
            return;
        };
        // Preserve the selected-picture identity check through nested wrappers.
        let expression: Arc<str> = Arc::from(effect.package.expression.as_ref());
        effect.package.expression = Arc::clone(&expression);
        *slot(&mut project, clip.id).expect("captured clip") = Some(effect);
        let [width, height] = project.settings.canvas.map(|edge| edge.max(1) as f32);
        let scale = (480.0 / width).min(270.0 / height).min(1.0);
        let target = [
            (width * scale).round().max(1.0) as u32,
            (height * scale).round().max(1.0) as u32,
        ];
        let mut cache = SceneCache::new();
        cache.set_max_texture_dimension(
            renderer
                .gpu_context()
                .device
                .limits()
                .max_texture_dimension_2d,
        );
        let player = &app.player;
        let (scene, status) =
            app.composition_levels
                .draw(ctx, &project, Some(request.audio), false, |audio_frame| {
                    build_scene_with_options(
                        &project,
                        time,
                        scale,
                        &mut cache,
                        |id| player.frame(id),
                        SceneOptions {
                            audio_frame,
                            ..Default::default()
                        },
                    )
                });
        if let Some(error) = cache.sample_error() {
            // Never leave an earlier successful texture visible for this failed
            // scene; only this requested picture is retired, not shared analysis.
            self.preview = None;
            self.cursor = None;
            self.request = None;
            self.audio_status = Some(status);
            self.error = Some(tr(crate::ui::scene_sample_error::key(error)));
            return;
        }
        let waiting = app.composition_levels.is_waiting();
        // A higher-priority source error can mask another source's Pending in
        // the summary. Always repaint once the shared pass finishes waiting.
        let redraw = self.preview.is_none()
            || self.audio_status.as_ref() != Some(&status)
            || (request.waiting && !waiting);
        request.waiting = waiting;
        self.request = Some(request);
        self.audio_status = Some(status);
        if !redraw {
            return;
        }
        // Missing analysis is shown through its own status. The selected effect
        // still gets genuine GPU validation and can be applied independently.
        // ReadySpectrum(None) is a valid early-time observation, not an error.
        if !contains_preview_color(&scene.layers, &expression) {
            self.request = None;
            self.error = Some(tr("custom-color-pause"));
            return;
        }
        self.cursor = preview_cursor(&scene.layers, &expression);
        let mut preview = renderer.fork();
        preview.render(&scale_scene(scene, target));
        self.error = preview.custom_color_error().map(str::to_owned);
        self.preview = Some(preview);
    }
}
