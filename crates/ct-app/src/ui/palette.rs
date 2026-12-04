//! Command palette (Ctrl+K): search and run any action by name.

use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
use egui::{
    Align2, Context, Frame, Id, Key, Margin, Modal, Modifiers, RichText, ScrollArea, TextEdit, vec2,
};

use crate::app::EditorApp;
use crate::palette_commands::{self, Entry};
use crate::theme::Palette;

#[cfg(test)]
mod input_tests;

#[derive(Debug, Default)]
pub struct PaletteState {
    pub query: String,
    pub selected: usize,
    focused: bool,
}

/// All matching commands remain discoverable, including unavailable operations.
pub fn matches(app: &EditorApp, query: &str) -> Vec<Entry> {
    palette_commands::matches_for(app, query)
}

pub fn show(ctx: &Context, app: &mut EditorApp) {
    let Some(mut state) = app.state.palette.take() else {
        return;
    };
    // Language commands include all native names, just like the language menu.
    app.fonts.ensure_cjk(ctx, app.settings.effective_language());
    let mut run = None;
    // Reserve palette keys before TextEdit, but resolve them only after it has
    // applied this frame's text/paste events to the query.
    let (down, up, enter) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::Enter),
        )
    });

    let id = Id::new("command_palette");
    let area = Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, 90.0));
    let modal = Modal::new(id)
        .area(area)
        .frame(Frame::popup(&ctx.global_style()).inner_margin(Margin::same(10)))
        .show_mirrored(ctx, |ui| {
            ui.set_width(540.0);
            let edit = ui.add(
                TextEdit::singleline(&mut state.query)
                    .hint_text(tr("palette-placeholder"))
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(8, 6)),
            );
            super::widgets::accessible_name(&edit, &tr("palette-placeholder"));
            if !state.focused {
                edit.request_focus();
                state.focused = true;
            }
            if edit.changed() {
                state.selected = 0;
            }
            let results = matches(app, &state.query);
            let count = results.len();
            state.selected = state.selected.min(count.saturating_sub(1));
            if count > 0 {
                if down {
                    state.selected = (state.selected + 1) % count;
                }
                if up {
                    state.selected = (state.selected + count - 1) % count;
                }
            }
            if enter {
                run = results
                    .get(state.selected)
                    .cloned()
                    .filter(|command| command.enabled(app));
            }
            ui.add_space(4.0);
            let palette = Palette::of(ui);
            // A floating Area remembers its last content height. Use the viewport
            // budget so a previous short query cannot constrain the next list.
            // Auto-shrink still keeps empty and single-result queries compact.
            let list_height = (ctx.content_rect().bottom() - ui.next_widget_position().y - 10.0)
                .clamp(0.0, 380.0);
            ScrollArea::vertical()
                .min_scrolled_height(list_height)
                .max_height(list_height)
                .show(ui, |ui| {
                    if results.is_empty() {
                        ui.label(RichText::new(tr("palette-no-results")).color(palette.text_weak));
                    }
                    for (index, action) in results.iter().enumerate() {
                        let selected = index == state.selected;
                        let response = row(ui, app, action, selected);
                        if selected && (down || up) {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            run = Some(action.clone());
                        }
                        if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO)
                        {
                            state.selected = index;
                        }
                    }
                });
        });

    let close = modal.should_close() || run.is_some();
    if let Some(command) = run {
        command.execute(app, ctx);
    }
    if !close {
        app.state.palette = Some(state);
    }
}

fn row(ui: &mut egui::Ui, app: &EditorApp, command: &Entry, selected: bool) -> egui::Response {
    let label = command.label();
    let shortcut = command
        .shortcut(app)
        .map(|shortcut| ui.ctx().format_shortcut(&shortcut))
        .unwrap_or_default();
    let response = ui.add_enabled(
        command.enabled(app),
        egui::Button::new(format!("{}  {label}", command.icon()))
            .selected(selected)
            .frame(false)
            .min_size(vec2(ui.available_width(), 30.0))
            .shortcut_text(shortcut),
    );
    super::widgets::accessible_name(&response, &label);
    response.on_disabled_hover_text(tr("palette-unavailable"))
}
