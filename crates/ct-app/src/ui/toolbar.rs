//! Project header: document context, file actions and recording/export shortcuts.

use ct_i18n::tr;
use egui::{Align, Button, Color32, Frame, Layout, Margin, Panel, RichText, vec2};
use egui_phosphor::regular as icon;

use crate::actions::Action;
use crate::app::EditorApp;
use crate::theme::{Palette, brand};
use crate::ui::widgets::{action_icon_button, action_tooltip};

pub fn show(ui: &mut egui::Ui, app: &mut EditorApp) {
    let palette = Palette::of(ui);
    Panel::top("toolbar")
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(14, 9)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let export = Button::new(
                        RichText::new(format!("{}  {}", icon::EXPORT, tr("toolbar-export")))
                            .color(palette.primary_text)
                            .strong(),
                    )
                    .fill(palette.primary)
                    .min_size(vec2(0.0, 34.0));
                    let tooltip = action_tooltip(ui, Action::Export, &app.settings.shortcuts);
                    if ui
                        .add_enabled(app.is_enabled(Action::Export), export)
                        .on_hover_text(&tooltip)
                        .on_disabled_hover_text(&tooltip)
                        .clicked()
                    {
                        app.state.run(Action::Export);
                    }
                    let record = Button::new(
                        RichText::new(format!("{}  {}", icon::RECORD, tr("toolbar-record")))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(brand::RECORD)
                    .min_size(vec2(0.0, 34.0));
                    let tooltip = action_tooltip(ui, Action::Record, &app.settings.shortcuts);
                    if ui
                        .add_enabled(app.is_enabled(Action::Record), record)
                        .on_hover_text(&tooltip)
                        .on_disabled_hover_text(&tooltip)
                        .clicked()
                    {
                        app.state.run(Action::Record);
                    }
                    ui.add_space(4.0);
                    action_icon_button(ui, app, Action::ToggleProperties);
                    action_icon_button(ui, app, Action::Training);
                    let layout = crate::timed_layout_review::commands::Command::Open;
                    let response = ui
                        .add_enabled(layout.enabled(app), Button::new(icon::FRAME_CORNERS))
                        .on_hover_text(layout.label());
                    crate::ui::widgets::accessible_name(&response, &layout.label());
                    if response.clicked() {
                        layout.execute(app, ui.ctx());
                    }
                    let automation = crate::automation::commands::Command::Open;
                    let active = app.automation.view().enabled;
                    let response = ui
                        .add(Button::new(RichText::new("API").strong()).selected(active))
                        .on_hover_text(automation.label());
                    crate::ui::widgets::accessible_name(&response, &automation.label());
                    if response.clicked() {
                        automation.execute(app, ui.ctx());
                    }
                    action_icon_button(ui, app, Action::CommandPalette);
                    ui.separator();
                    action_icon_button(ui, app, Action::Redo);
                    action_icon_button(ui, app, Action::Undo);
                    ui.separator();
                    action_icon_button(ui, app, Action::SaveProject);
                    action_icon_button(ui, app, Action::OpenProject);
                    action_icon_button(ui, app, Action::ImportMedia);

                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if ui.available_width() > 340.0 {
                            ui.label(RichText::new(ct_brand::APP_NAME).color(palette.text_weak));
                            ui.label(RichText::new("/").color(palette.text_weak));
                        }
                        if app.doc.is_dirty() {
                            ui.label(RichText::new("•").color(palette.text_weak))
                                .on_hover_text(tr("toolbar-unsaved"));
                        }
                        let name = app.doc.name();
                        let text = RichText::new(&name).strong();
                        let label = ui.add(egui::Label::new(text).truncate());
                        if ui.is_rect_visible(label.rect) && app.fonts.needs_cjk_for_text(&name) {
                            app.fonts
                                .ensure_cjk(ui.ctx(), app.settings.effective_language());
                        }
                        label.on_hover_text(name);
                    });
                });
            });
        });
}
