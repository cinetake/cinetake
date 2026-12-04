//! The same portable bindings drive this editor, menus and dispatch.

use crate::ui::direction::GridExt as _;
use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
use egui::{Context, Event, Id, Key, Modal};

use crate::app::EditorApp;
use crate::shortcuts::{Binding, Platform, ShortcutError, Target};
use crate::ui::widgets::accessible_name;

pub fn show(ctx: &Context, app: &mut EditorApp) {
    capture(ctx, app);
    let modal = Modal::new(Id::new("shortcut_editor")).show_mirrored(ctx, |ui| {
        ui.set_width(780.0);
        ui.heading(tr("shortcut-title"));
        ui.label(tr("shortcut-help"));
        let filter = ui.add(
            egui::TextEdit::singleline(&mut app.state.shortcuts.search)
                .hint_text(tr("shortcut-search"))
                .desired_width(f32::INFINITY),
        );
        accessible_name(&filter, &tr("shortcut-search"));
        if let Some(target) = app.state.shortcuts.capture {
            ui.label(ct_i18n::tr!("shortcut-capturing", action = target.label()));
        }
        if let Some(error) = &app.state.shortcuts.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error_text(error));
        }
        ui.separator();
        let search = app.state.shortcuts.search.to_lowercase();
        egui::ScrollArea::vertical()
            .max_height(430.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("shortcut_rows")
                    .num_columns(5)
                    .max_col_width(240.0)
                    .spacing([12.0, 7.0])
                    .show_in_direction(ui, |ui| {
                        for target in Target::all()
                            .into_iter()
                            .filter(|target| target.label().to_lowercase().contains(&search))
                        {
                            let label = target.label();
                            ui.add(egui::Label::new(&label).wrap().halign(egui::Align::Min));
                            let shortcuts = match target {
                                Target::Action(action) => app
                                    .settings
                                    .shortcuts
                                    .table()
                                    .into_iter()
                                    .filter_map(|(binding, a)| (action == a).then_some(binding))
                                    .collect::<Vec<_>>(),
                                _ => app
                                    .settings
                                    .shortcuts
                                    .bindings(target)
                                    .iter()
                                    .filter_map(|binding| binding.for_platform(Platform::current()))
                                    .collect(),
                            };
                            let text = shortcuts
                                .iter()
                                .map(|binding| ctx.format_shortcut(binding))
                                .collect::<Vec<_>>()
                                .join(" / ");
                            ui.label(if text.is_empty() {
                                tr("shortcut-unassigned")
                            } else {
                                text
                            });
                            let change = ui.button(tr("shortcut-change"));
                            accessible_name(
                                &change,
                                &ct_i18n::tr!("shortcut-change-action", action = label.clone()),
                            );
                            if change.clicked() {
                                app.state.shortcuts.capture = Some(target);
                                app.state.shortcuts.error = None;
                                ui.memory_mut(|memory| memory.surrender_focus(filter.id));
                            }
                            let clear = ui.add_enabled(
                                !shortcuts.is_empty(),
                                egui::Button::new(tr("shortcut-clear")),
                            );
                            accessible_name(
                                &clear,
                                &ct_i18n::tr!("shortcut-clear-action", action = label.clone()),
                            );
                            if clear.clicked() {
                                let _ = app.settings.shortcuts.set(target, None);
                                app.state.shortcuts.capture = None;
                                app.state.shortcuts.error = None;
                                app.save_settings();
                            }
                            let reset = ui.add_enabled(
                                app.settings.shortcuts.is_overridden(target),
                                egui::Button::new(tr("shortcut-reset")),
                            );
                            accessible_name(
                                &reset,
                                &ct_i18n::tr!("shortcut-reset-action", action = label),
                            );
                            if reset.clicked() {
                                app.state.shortcuts.error =
                                    app.settings.shortcuts.reset_checked(target).err();
                                app.state.shortcuts.capture = None;
                                app.save_settings();
                            }
                            ui.end_row();
                        }
                    });
            });
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !app.settings.shortcuts.is_default(),
                    egui::Button::new(tr("shortcut-reset-all")),
                )
                .clicked()
            {
                app.settings.shortcuts.reset_all();
                app.state.shortcuts.capture = None;
                app.state.shortcuts.error = None;
                app.save_settings();
            }
            if ui.button(tr("shortcut-back")).clicked() {
                close(app);
            }
        });
    });
    if modal.should_close() && app.state.shortcuts.capture.is_none() {
        close(app);
    }
}

fn close(app: &mut EditorApp) {
    app.state.shortcuts.open = false;
    app.state.shortcuts.capture = None;
    app.state.shortcuts.error = None;
}

fn capture(ctx: &Context, app: &mut EditorApp) {
    let Some(target) = app.state.shortcuts.capture else {
        return;
    };
    let mut captured = None;
    ctx.input_mut(|input| {
        input.events.retain(|event| {
            if let Event::Key {
                key,
                modifiers,
                pressed: true,
                repeat: false,
                ..
            } = event
            {
                captured.get_or_insert((*key, *modifiers));
                false
            } else {
                !matches!(event, Event::Text(_))
            }
        });
    });
    let Some((key, modifiers)) = captured else {
        return;
    };
    app.state.shortcuts.capture = None;
    if key == Key::Escape && modifiers.is_none() {
        return;
    }
    let binding = Binding::from_event(key, modifiers, Platform::current());
    app.state.shortcuts.error = app.settings.shortcuts.set(target, Some(binding)).err();
    if app.state.shortcuts.error.is_none() {
        app.save_settings();
    }
}

fn error_text(error: &ShortcutError) -> String {
    match error {
        ShortcutError::Conflict(target) => {
            ct_i18n::tr!("shortcut-conflict", action = target.label())
        }
        ShortcutError::InvalidKey | ShortcutError::ReservedEscape => tr("shortcut-invalid"),
        ShortcutError::UnsupportedGlobalKey => tr("shortcut-global-unsupported"),
    }
}
