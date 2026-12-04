//! Passive composition review in the native fullscreen viewport.
use crate::{actions::Action, app::EditorApp, preview::Preview, theme::Palette};
use ct_i18n::tr;
use ct_model::Time;
use egui::{
    Color32, Frame, Key, Layout, Margin, Modifiers, Panel, Rect, RichText, Ui, ViewportCommand,
};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub struct State {
    restore_fullscreen: Option<bool>,
    saved_preview: Option<Preview>,
    pub last_rect: Option<Rect>,
    owns_frame: bool,
}

impl State {
    pub fn is_open(&self) -> bool {
        self.restore_fullscreen.is_some()
    }

    /// Call before handling any input, including native close requests.
    pub fn begin_frame(&mut self) {
        self.owns_frame = self.is_open();
    }

    /// Entry and exit retain input ownership for the whole current action batch.
    pub fn owns_frame(&self) -> bool {
        self.owns_frame
    }

    fn begin(&mut self, original: Option<bool>) -> Option<ViewportCommand> {
        if self.is_open() {
            return None;
        }
        // Some embedded backends cannot report their native state. They still get
        // a full-window review view and restore the ordinary window on exit.
        self.restore_fullscreen = Some(original.unwrap_or(false));
        self.owns_frame = true;
        Some(ViewportCommand::Fullscreen(true))
    }

    fn end(&mut self) -> Option<ViewportCommand> {
        self.last_rect = None;
        self.restore_fullscreen.take().map(|restore| {
            self.owns_frame = true;
            ViewportCommand::Fullscreen(restore)
        })
    }
}

pub fn permitted(action: Action) -> bool {
    matches!(
        action,
        Action::FullscreenPreview
            | Action::PlayPause
            | Action::GotoStart
            | Action::GotoEnd
            | Action::PrevFrame
            | Action::NextFrame
            | Action::PrevEditPoint
            | Action::NextEditPoint
            | Action::PrevMarker
            | Action::NextMarker
            | Action::LoopPlayback
            | Action::Quit
    )
}

pub fn can_open(app: &EditorApp) -> bool {
    let state = &app.state;
    !app.is_dragging_edit()
        && !app.recording_recovery_open()
        && !app.is_recorder_open()
        && !app.is_placing_narration()
        && !app.media.is_busy()
        && !state.library.is_saving()
        && state.palette.is_none()
        && !state.show_preferences
        && !state.show_about
        && !state.update_check.open
        && state.pending.is_none()
        && !app.can_offer_recovery()
        && state.export_dialog.is_none()
        && state.export_run.is_none()
        && !state.project_package.is_busy()
        && !state.media_replace.is_open()
        && !state.image_sequence.is_open()
        && !state.project_theme.open
        && !state.project_format.is_open()
        && state.track_settings.is_none()
        && state.timeline.ducking_editor.is_none()
        && !state.markers.open
        && state.quick_layout.is_none()
        && state.batch_export.is_none()
        && !state.shortcuts.open
}

pub fn toggle(ctx: &egui::Context, app: &mut EditorApp) {
    if app.state.fullscreen_preview.is_open() {
        exit(ctx, app);
        return;
    }
    if !can_open(app) || egui::DragAndDrop::has_any_payload(ctx) {
        return;
    }
    app.finish_live_edit();
    let original = ctx.input(|input| input.viewport().fullscreen);
    let Some(command) = app.state.fullscreen_preview.begin(original) else {
        return;
    };
    app.state.timeline.cancel_range_drag();
    if let Some(mut preview) = app.preview.take() {
        preview.player_mut().pause();
        app.state.fullscreen_preview.saved_preview = Some(preview);
    }
    app.state.preview_time = None;
    ctx.send_viewport_cmd(command);
    ctx.request_repaint();
}

/// Also called before native close prompts, so they appear in the restored editor.
pub fn exit(ctx: &egui::Context, app: &mut EditorApp) {
    let Some(command) = app.state.fullscreen_preview.end() else {
        return;
    };
    if let Some(preview) = app.state.fullscreen_preview.saved_preview.take() {
        // Restoring a source preview never starts a second audio player or resumes
        // audio unexpectedly; its position and rendered picture are preserved.
        app.player.pause();
        app.preview = Some(preview);
    }
    ctx.send_viewport_cmd(command);
    ctx.request_repaint();
}

/// Returns true while review owns keyboard input, including its exit frame.
pub fn shortcuts(ctx: &egui::Context, app: &mut EditorApp) -> bool {
    if !app.state.fullscreen_preview.is_open() {
        return false;
    }
    let exit_requested = ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    if exit_requested {
        exit(ctx, app);
        return true;
    }
    let mut actions = Vec::new();
    ctx.input_mut(|input| {
        for (shortcut, action) in app.settings.shortcuts.table() {
            if permitted(action) && input.consume_shortcut(&shortcut) {
                actions.push(action);
            }
        }
    });
    for action in actions {
        app.state.run(action);
    }
    true
}

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    let palette = Palette::of(ui);
    Panel::top("fullscreen-preview-header")
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(12, 8)),
        )
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(ct_i18n::tr!(
                        "fullscreen-preview-title",
                        name = composition_name(app)
                    ))
                    .strong(),
                );
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("fullscreen-preview-exit")).clicked() {
                        app.state.run(Action::FullscreenPreview);
                    }
                });
            });
        });
    super::canvas::transport(ui, app, &palette);
    Panel::bottom("fullscreen-preview-seek")
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(12, 5)),
        )
        .show(ui, |ui| {
            let duration = app.timeline_end();
            let mut fraction = if duration > Time::ZERO {
                (app.state.playhead.as_seconds() / duration.as_seconds()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            ui.horizontal(|ui| {
                ui.label(tr("fullscreen-preview-seek"));
                ui.spacing_mut().slider_width = ui.available_width().max(1.0);
                let response = ui.add_enabled(
                    duration > Time::ZERO,
                    egui::Slider::new(&mut fraction, 0.0..=1.0).show_value(false),
                );
                super::widgets::accessible_name(&response, &tr("fullscreen-preview-seek"));
                if response.changed() {
                    app.player.pause();
                    app.state.preview_time = None;
                    app.state.playhead = app
                        .frame_rate()
                        .snap_floor(Time::from_seconds(duration.as_seconds() * fraction));
                }
            });
        });
    egui::CentralPanel::default()
        .frame(Frame::new().fill(Color32::BLACK))
        .show(ui, |ui| {
            let viewport = ui.available_rect_before_wrap();
            let rect = super::canvas::canvas_rect(viewport, app.canvas_size(), None);
            app.state.fullscreen_preview.last_rect = Some(rect);
            super::composition_view::draw(ui, app, rect, viewport);
        });
}

fn composition_name(app: &EditorApp) -> String {
    if let Some((&id, parent)) = app.doc.editor.path().split_last() {
        app.root_project()
            .timeline
            .at_path(parent)
            .and_then(|timeline| timeline.clip(id))
            .and_then(|clip| clip.name.clone())
            .unwrap_or_else(|| tr("group-default-name"))
    } else {
        app.doc.name()
    }
}
