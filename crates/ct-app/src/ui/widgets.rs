//! Small reusable widgets.

use egui::{Button, Response, RichText, Ui, vec2};

use crate::actions::Action;
use crate::app::EditorApp;

/// Combo boxes whose list also closes after a choice made without the pointer.
///
/// egui closes a combo-box list only on a pointer click. A choice through UI
/// Automation (a screen reader's click) or Enter/Space on the focused entry
/// sets the value but left the list open until Esc. Use `show_choices` in
/// place of `show_ui`.
pub trait ComboBoxExt {
    fn show_choices<R>(
        self,
        ui: &mut Ui,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>>;
}

impl ComboBoxExt for egui::ComboBox {
    fn show_choices<R>(
        self,
        ui: &mut Ui,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>> {
        self.show_ui(ui, |ui| {
            // Right to left, the choices align to the right like the rest of the UI.
            let inner = crate::ui::direction::content(ui, contents);
            close_after_accessible_choice(ui);
            inner
        })
    }
}

/// Closes the popup that `ui` belongs to when one of its widgets was clicked
/// this pass through accessibility or the keyboard (pointer clicks close it
/// already).
fn close_after_accessible_choice(ui: &Ui) {
    let ctx = ui.ctx();
    let layer = ui.layer_id();
    let ids: Vec<egui::Id> = ctx.viewport(|viewport| {
        viewport
            .this_pass
            .widgets
            .get_layer(layer)
            .map(|widget| widget.id)
            .collect()
    });
    // Enter/Space typed into a text field must not count as a choice.
    let keys = !ctx.text_edit_focused()
        && ctx.input(|input| {
            input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
        });
    let chosen = ids.into_iter().any(|id| {
        let accessible = ctx
            .input(|input| input.has_accesskit_action_request(id, egui::accesskit::Action::Click));
        let keyboard = keys && ctx.memory(|memory| memory.has_focus(id));
        (accessible || keyboard) && ctx.read_response(id).is_some_and(|r| r.clicked())
    });
    if chosen {
        ui.close();
    }
}

/// Draw a full content label inside an open tooltip, using the standard tooltip width.
pub(crate) fn content_tooltip(ui: &mut Ui, fonts: &crate::fonts::FontState, text: &str) -> bool {
    ui.set_max_width(ui.spacing().tooltip_width);
    let response = ui.label(text);
    ui.is_rect_visible(response.rect) && fonts.needs_cjk_for_text(text)
}

/// Tooltip text "Label (Shortcut)".
pub fn action_tooltip(
    ui: &Ui,
    action: Action,
    shortcuts: &crate::shortcuts::ShortcutSettings,
) -> String {
    match shortcuts.primary(action) {
        Some(s) => format!("{} ({})", action.label(), ui.ctx().format_shortcut(&s)),
        None => action.label(),
    }
}

/// Frameless icon button.
pub fn icon_button(ui: &mut Ui, icon: &str, tooltip: &str, enabled: bool) -> Response {
    let response = ui.add_enabled(
        enabled,
        Button::new(RichText::new(icon).size(17.0))
            .frame(false)
            .min_size(vec2(28.0, 26.0)),
    );
    accessible_name(&response, tooltip);
    response
        .on_hover_text(tooltip)
        .on_disabled_hover_text(tooltip)
}

/// Names a widget for screen readers and UI Automation. Icon-only widgets need it:
/// their own label is just the icon glyph.
pub fn accessible_name(response: &Response, name: &str) {
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_label(name));
}

/// Checkbox without text of its own (its row's label stands next to it), named after
/// that row for assistive technology.
pub fn row_checkbox(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let response = ui.checkbox(on, "");
    accessible_name(&response, name);
    response
}

/// Color button (straight RGBA) named for assistive technology.
pub fn color_button(ui: &mut Ui, color: &mut [u8; 4], name: &str) -> Response {
    // egui round-trips through premultiplied colors even without input. Retain the
    // original straight RGBA bytes until the user actually changes the picker.
    let mut draft = *color;
    let response = ui.color_edit_button_srgba_unmultiplied(&mut draft);
    if response.changed() {
        *color = draft;
    }
    accessible_name(&response, name);
    response
}

/// Names an icon-only on/off button and tells assistive technology its state.
pub fn accessible_toggle(response: &Response, name: &str, on: bool) {
    use egui::accesskit::Toggled;
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_label(name);
        node.set_toggled(if on { Toggled::True } else { Toggled::False });
    });
}

/// Icon button bound to an action; queues the action when clicked.
pub fn action_icon_button(ui: &mut Ui, app: &mut EditorApp, action: Action) -> Response {
    let tooltip = action_tooltip(ui, action, &app.settings.shortcuts);
    let response = icon_button(ui, action.icon(), &tooltip, app.is_enabled(action));
    if response.clicked() {
        app.state.run(action);
    }
    response
}

/// Menu entry bound to an action, showing its icon and shortcut.
pub fn action_menu_item(ui: &mut Ui, app: &mut EditorApp, action: Action) {
    action_menu_toggle(ui, app, action, None);
}

/// Menu entry with an optional checked state.
pub fn action_menu_toggle(ui: &mut Ui, app: &mut EditorApp, action: Action, checked: Option<bool>) {
    let shortcut = app
        .settings
        .shortcuts
        .primary(action)
        .map(|s| ui.ctx().format_shortcut(&s))
        .unwrap_or_default();
    let icon = match checked {
        Some(true) => egui_phosphor::regular::CHECK,
        Some(false) => " ",
        None => action.icon(),
    };
    let label = format!("{icon}  {}", action.label());
    let button = if crate::ui::direction::is_rtl(ui.ctx()) {
        // Right to left, the label starts at the right and the shortcut sits left.
        Button::new((
            egui::RichText::new(shortcut).weak(),
            egui::Atom::grow(),
            label,
        ))
    } else {
        Button::new(label).shortcut_text(shortcut)
    };
    if ui.add_enabled(app.is_enabled(action), button).clicked() {
        app.state.run(action);
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Pick {
        A,
        B,
        C,
    }

    fn pick_harness(choices: bool) -> Harness<'static, (Pick, String)> {
        Harness::new_ui_state(
            move |ui, (pick, filter): &mut (Pick, String)| {
                let combo = egui::ComboBox::from_id_salt("pick").selected_text(format!("{pick:?}"));
                let contents = |ui: &mut Ui| {
                    ui.text_edit_singleline(filter);
                    for value in [Pick::A, Pick::B, Pick::C] {
                        ui.selectable_value(pick, value, format!("Item {value:?}"));
                    }
                };
                if choices {
                    combo.show_choices(ui, contents);
                } else {
                    combo.show_ui(ui, contents);
                }
            },
            (Pick::A, String::new()),
        )
    }

    fn open(harness: &mut Harness<'static, (Pick, String)>) {
        harness.get_by_role(Role::ComboBox).click();
        harness.run();
        assert!(harness.query_by_label("Item B").is_some(), "the list opens");
    }

    #[test]
    fn a_combo_choice_without_the_pointer_closes_the_list() {
        // egui alone keeps the list open after an accessible click.
        let mut plain = pick_harness(false);
        open(&mut plain);
        plain.get_by_label("Item B").click_accesskit();
        plain.run();
        assert_eq!(plain.state().0, Pick::B);
        assert!(
            plain.query_by_label("Item C").is_some(),
            "egui baseline stays open"
        );

        let mut harness = pick_harness(true);
        open(&mut harness);
        harness.get_by_label("Item B").click_accesskit();
        harness.run();
        assert_eq!(harness.state().0, Pick::B, "the accessible click chooses");
        assert!(
            harness.query_by_label("Item C").is_none(),
            "and closes the list"
        );

        open(&mut harness);
        harness.get_by_label("Item C").focus();
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(
            harness.state().0,
            Pick::C,
            "Enter on the focused entry chooses"
        );
        assert!(
            harness.query_by_label("Item A").is_none(),
            "and closes the list"
        );

        open(&mut harness);
        harness.get_by_label("Item A").click();
        harness.run();
        assert_eq!(harness.state().0, Pick::A);
        assert!(
            harness.query_by_label("Item B").is_none(),
            "a pointer click still closes it"
        );
    }

    #[test]
    fn every_combo_box_closes_after_an_accessible_choice() {
        fn visit(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("source folder") {
                let path = entry.expect("source entry").path();
                if path.is_dir() {
                    visit(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && !path.ends_with("ui/widgets.rs")
                    && std::fs::read_to_string(&path)
                        .expect("source file")
                        .contains(".show_ui(")
                {
                    found.push(path.display().to_string());
                }
            }
        }
        let mut found = Vec::new();
        visit(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert!(
            found.is_empty(),
            "use ComboBoxExt::show_choices instead of show_ui: {found:?}"
        );
    }

    #[test]
    fn typing_space_into_a_field_in_the_list_keeps_it_open() {
        let mut harness = pick_harness(true);
        open(&mut harness);
        harness.get_by_role(Role::TextInput).focus();
        harness.run();
        harness.key_press(egui::Key::Space);
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(harness.state().0, Pick::A);
        assert!(
            harness.query_by_label("Item B").is_some(),
            "typing is not a choice"
        );
    }

    #[test]
    fn displaying_color_buttons_never_changes_unedited_rgba() {
        let context = egui::Context::default();
        for expected in [
            [35, 32, 26, 100],
            [4, 10, 20, 140],
            [1, 17, 253, 1],
            [13, 42, 99, 0],
        ] {
            let mut color = expected;
            for _ in 0..3 {
                let mut output = context.run_ui(egui::RawInput::default(), |ui| {
                    assert!(!color_button(ui, &mut color, "Color").changed());
                });
                output.textures_delta.clear();
                assert_eq!(color, expected, "displaying a color picker is not an edit");
            }
        }
    }
}
