//! A draft composition preview followed by one post-recording layout command.

use crate::ui::direction::ShowMirrored as _;
use ct_engine::composition::{SceneOptions, build_scene_with_options, scale_scene};
use ct_engine::scene_cache::SceneCache;
use ct_i18n::tr;
use ct_model::{ClipId, Project, Time};
use egui::{Context, Id, Modal, Slider, Ui, vec2};

use crate::app::EditorApp;
use crate::canvas_render::CanvasRenderer;
use crate::quick_layout::{self, Aspect, CameraShape, Corner, FrameStyle, LayoutOptions};
use crate::ui::widgets::{accessible_name, color_button};

mod video;

pub struct State {
    screen: ClipId,
    camera: Option<ClipId>,
    original: Project,
    candidate: Project,
    options: LayoutOptions,
    applied_options: LayoutOptions,
    time: Time,
    audio_stamp: crate::composition_levels::Stamp,
    level_stale: bool,
    refresh_requested: bool,
    renderer: Option<CanvasRenderer>,
    cache: SceneCache,
}

/// Opening the step never changes the recording or creates an undo entry.
pub fn open(app: &mut EditorApp, screen: ClipId, camera: Option<ClipId>) {
    app.finish_live_edit();
    app.player.pause();
    app.preview = None;
    app.sync_composition_levels();
    let original = app.project().clone();
    let options = LayoutOptions::from_project(&original);
    app.state.quick_layout = Some(State {
        candidate: original.clone(),
        original,
        options: options.clone(),
        applied_options: options,
        screen,
        camera,
        time: app.state.playhead,
        audio_stamp: app.composition_levels.stamp(),
        level_stale: false,
        refresh_requested: false,
        renderer: app.canvas_renderer.as_ref().map(CanvasRenderer::fork),
        cache: SceneCache::new(),
    });
}

fn choices<T: Copy + PartialEq>(ui: &mut Ui, label: &str, value: &mut T, values: &[(T, &str)]) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr(label));
        for (choice, name) in values {
            ui.selectable_value(value, *choice, tr(name));
        }
    });
}

pub fn show(ctx: &Context, app: &mut EditorApp) {
    let Some(mut state) = app.state.quick_layout.take() else {
        return;
    };
    let mut apply = false;
    let mut skip = false;
    let modal = Modal::new(Id::new("quick-layout")).show_mirrored(ctx, |ui| {
        ui.set_width(540.0_f32.min(ctx.content_rect().width() - 40.0));
        ui.heading(tr("quick-layout-title"));
        ui.label(tr("quick-layout-description"));
        egui::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 160.0).max(180.0))
            .show(ui, |ui| {
                choices(
                    ui,
                    "quick-layout-aspect",
                    &mut state.options.aspect,
                    &[
                        (Aspect::Current, "quick-layout-current"),
                        (Aspect::Landscape, "quick-layout-landscape"),
                        (Aspect::Portrait, "quick-layout-portrait"),
                        (Aspect::Square, "quick-layout-square"),
                    ],
                );
                ui.horizontal(|ui| {
                    ui.label(tr("quick-layout-background"));
                    color_button(
                        ui,
                        &mut state.options.background,
                        &tr("quick-layout-background"),
                    );
                });
                let response = ui.add(
                    Slider::new(&mut state.options.padding, 0.0..=0.2)
                        .text(tr("quick-layout-padding")),
                );
                accessible_name(&response, &tr("quick-layout-padding"));
                choices(
                    ui,
                    "quick-layout-frame",
                    &mut state.options.frame,
                    &[
                        (FrameStyle::None, "quick-layout-frame-none"),
                        (FrameStyle::Border, "quick-layout-frame-border"),
                        (FrameStyle::Soft, "quick-layout-frame-soft"),
                    ],
                );
                if state.camera.is_some() {
                    choices(
                        ui,
                        "quick-layout-camera",
                        &mut state.options.camera_shape,
                        &[
                            (CameraShape::Rectangle, "quick-layout-camera-rectangle"),
                            (CameraShape::Circle, "quick-layout-camera-circle"),
                            (CameraShape::Hidden, "quick-layout-camera-hidden"),
                        ],
                    );
                    let response = ui.add(
                        Slider::new(&mut state.options.camera_size, 0.1..=0.5)
                            .text(tr("quick-layout-camera-size")),
                    );
                    accessible_name(&response, &tr("quick-layout-camera-size"));
                    choices(
                        ui,
                        "quick-layout-camera-position",
                        &mut state.options.camera_corner,
                        &[
                            (Corner::TopLeft, "quick-layout-top-left"),
                            (Corner::TopRight, "quick-layout-top-right"),
                            (Corner::BottomLeft, "quick-layout-bottom-left"),
                            (Corner::BottomRight, "quick-layout-bottom-right"),
                        ],
                    );
                }
                if state.options != state.applied_options {
                    let mut candidate = state.original.clone();
                    if quick_layout::apply(
                        &mut candidate,
                        state.screen,
                        state.camera,
                        &state.options,
                    )
                    .is_ok()
                    {
                        state.candidate = candidate;
                        state.applied_options = state.options.clone();
                    }
                }
                preview(ui, app, &mut state);
            });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            apply = ui
                .add_enabled(
                    !state.level_stale,
                    egui::Button::new(tr("quick-layout-apply")),
                )
                .clicked();
            skip = ui.button(tr("quick-layout-skip")).clicked();
        });
    });
    if state.refresh_requested {
        state.refresh_requested = false;
        app.state.quick_layout = Some(state);
        crate::composition_levels::commands::Command::RefreshLayout.execute(app);
        return;
    }
    if apply {
        let mut candidate = app.project().clone();
        match quick_layout::apply(&mut candidate, state.screen, state.camera, &state.options) {
            Ok(()) => {
                app.edit(&tr("quick-layout-title"), |project| {
                    *project = candidate;
                    Ok(())
                });
            }
            Err(_) => app.notify(tr("quick-layout-error"), true),
        }
    } else if !skip && !modal.should_close() {
        app.state.quick_layout = Some(state);
    }
}

fn preview(ui: &mut Ui, app: &mut EditorApp, state: &mut State) {
    app.sync_composition_levels();
    let canvas = state.candidate.settings.canvas;
    let scale = (ui.available_width() / canvas[0] as f32).min(260.0 / canvas[1] as f32);
    let size = vec2(canvas[0] as f32 * scale, canvas[1] as f32 * scale);
    let pixels = size * ui.ctx().pixels_per_point();
    let target = app.settings.performance.preview_quality.target([
        pixels.x.round().max(1.0) as u32,
        pixels.y.round().max(1.0) as u32,
    ]);
    let mut video = video::Frames::new(app, state);
    let project = &state.candidate;
    let cache = &mut state.cache;
    let player = &mut app.player;
    let (scene, levels) = app.composition_levels.draw(
        ui.ctx(),
        project,
        Some(state.audio_stamp),
        false,
        |audio_frame| {
            build_scene_with_options(
                project,
                state.time,
                target[0] as f32 / canvas[0] as f32,
                cache,
                |id| video.get(player, id),
                SceneOptions {
                    audio_frame,
                    ..Default::default()
                },
            )
        },
    );
    let video_stale = video.is_stale();
    state.level_stale = video_stale || levels == crate::composition_levels::Status::Stale;
    if video_stale {
        ui.label(tr("quick-layout-source-stale"));
    }
    crate::composition_levels::show_status(ui, app, &levels);
    if state.level_stale && ui.button(tr("audio-levels-layout-refresh")).clicked() {
        state.refresh_requested = true;
    }
    if let Some(error) = cache.sample_error() {
        ui.colored_label(
            ui.visuals().error_fg_color,
            tr(crate::ui::scene_sample_error::key(error)),
        );
        return;
    }
    let Some(renderer) = &mut state.renderer else {
        ui.label(tr("canvas-no-gpu"));
        return;
    };
    let texture = renderer.render(&scale_scene(scene, target));
    let response = ui.image((texture, size));
    accessible_name(&response, &tr("quick-layout-preview"));
}

/// Refresh a stale candidate from the current project without changing history.
pub fn refresh(app: &mut EditorApp) {
    let Some(mut state) = app.state.quick_layout.take() else {
        return;
    };
    app.sync_composition_levels();
    let original = app.project().clone();
    let mut candidate = original.clone();
    if quick_layout::apply(&mut candidate, state.screen, state.camera, &state.options).is_ok() {
        state.original = original;
        state.candidate = candidate;
        state.applied_options = state.options.clone();
        state.time = app.state.playhead;
        state.audio_stamp = app.composition_levels.stamp();
        state.level_stale = false;
        state.cache = SceneCache::new();
    } else {
        app.notify(tr("quick-layout-error"), true);
    }
    app.state.quick_layout = Some(state);
}

#[cfg(test)]
#[path = "quick_layout/levels_tests.rs"]
mod levels_tests;

#[cfg(test)]
#[path = "quick_layout/proxy_tests.rs"]
mod proxy_tests;
