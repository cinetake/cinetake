use crate::EditorApp;
use crate::canvas_render::CanvasRenderer;
use ct_engine::TimelinePlayer;
use ct_engine::composition::{SceneOptions, build_scene_with_options, scale_scene};
use ct_engine::scene_cache::SceneCache;
use ct_model::{ClipId, ClipSource, Project, Time};
use egui::{Context, Ui, vec2};
use std::sync::Arc;

pub(super) struct Preview {
    player: TimelinePlayer,
    project: Arc<Project>,
    renderer: Option<CanvasRenderer>,
    cache: SceneCache,
    time: Time,
}

impl Preview {
    pub(super) fn is_ready(&self) -> bool {
        self.renderer.is_some() && self.player.frames_ready()
    }
    pub(super) fn new(
        project: Arc<Project>,
        missing_camera: Option<ClipId>,
        time: Time,
        ctx: &Context,
        renderer: Option<&CanvasRenderer>,
    ) -> Self {
        let repaint = ctx.clone();
        let decoder_project =
            if let Some(at) = missing_camera.and_then(|id| project.timeline.find(id)) {
                // Keep all clip IDs and the actual scene intact. Only this silent
                // decoder omits the absent camera picture inside the fallback range.
                let mut inputs = project.as_ref().clone();
                let camera = &mut inputs.timeline.tracks[at.track].clips[at.index];
                if let ClipSource::Media { video_stream, .. } = &mut camera.source {
                    *video_stream = None;
                }
                Arc::new(inputs)
            } else {
                Arc::clone(&project)
            };
        let mut player =
            TimelinePlayer::new(decoder_project, None, move || repaint.request_repaint());
        player.seek(time);
        Self {
            player,
            project,
            renderer: renderer.map(CanvasRenderer::fork),
            cache: SceneCache::new(),
            time,
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, app: &mut EditorApp, time: Time) {
        if self.time != time {
            self.time = time;
            self.player.seek(time);
        }
        self.player.update();
        if !self.player.frames_ready() {
            ui.ctx().request_repaint();
        }
        let canvas = self.project.settings.canvas;
        let scale = (ui.available_width() / canvas[0].max(1) as f32)
            .min(260.0 / canvas[1].max(1) as f32)
            .max(0.01);
        let size = vec2(canvas[0] as f32 * scale, canvas[1] as f32 * scale);
        let pixels = size * ui.ctx().pixels_per_point();
        let target = app.settings.performance.preview_quality.target([
            pixels.x.round().max(1.0) as u32,
            pixels.y.round().max(1.0) as u32,
        ]);
        app.sync_composition_levels();
        let project = &self.project;
        let player = &self.player;
        let cache = &mut self.cache;
        let (scene, levels) =
            app.composition_levels
                .draw(ui.ctx(), project, None, false, |audio_frame| {
                    build_scene_with_options(
                        project,
                        time,
                        target[0] as f32 / canvas[0].max(1) as f32,
                        cache,
                        |id| player.frame(id),
                        SceneOptions {
                            audio_frame,
                            ..Default::default()
                        },
                    )
                });
        crate::composition_levels::show_status(ui, app, &levels);
        if let Some(error) = cache.sample_error() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                ct_i18n::tr(crate::ui::scene_sample_error::key(error)),
            );
            return;
        }
        if let Some(renderer) = &mut self.renderer {
            let texture = renderer.render(&scale_scene(scene, target));
            let response = ui.image((texture, size));
            crate::ui::widgets::accessible_name(&response, &ct_i18n::tr("timed-layout-preview"));
        } else {
            ui.label(ct_i18n::tr("canvas-no-gpu"));
        }
    }
}
