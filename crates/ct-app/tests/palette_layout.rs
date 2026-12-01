//! Query changes must not trap the palette in its previous short result height.
use ct_app::{EditorApp, settings::Settings, ui};
use egui::{Id, Key, Modifiers, Rect, Vec2, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};

fn editor(ctx: &egui::Context) -> EditorApp {
    let mut app = EditorApp::new(
        ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let mut palette = ui::palette::PaletteState::default();
    palette.query = "Reset properties".into();
    app.state.palette = Some(palette);
    app
}

fn area(h: &Harness<'_, Option<EditorApp>>) -> Rect {
    h.ctx
        .memory(|memory| memory.area_rect(Id::new("command_palette")))
        .expect("the real palette modal has been laid out")
}

fn query(h: &mut Harness<'_, Option<EditorApp>>, text: &str) {
    h.get_by_role_and_label(Role::TextInput, &ct_i18n::tr("palette-placeholder"))
        .click();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.event(egui::Event::Text(text.into()));
    h.run();
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .state
            .palette
            .as_ref()
            .unwrap()
            .query,
        text
    );
}

fn check(size: Vec2) {
    let mut h = Harness::builder().with_size(size).build_ui_state(
        |ui, app: &mut Option<EditorApp>| {
            let app = app.get_or_insert_with(|| editor(ui.ctx()));
            ui::palette::show(ui.ctx(), app);
        },
        None,
    );
    h.run();
    let app = h.state().as_ref().unwrap();
    assert_eq!(ui::palette::matches(app, "Reset properties").len(), 1);
    let short = area(&h);
    assert!(
        short.height() < 160.0,
        "one result should not reserve a tall empty list: {short:?}"
    );

    query(&mut h, "Speed");
    let app = h.state().as_ref().unwrap();
    assert!(
        ui::palette::matches(app, "Speed").len() >= 12,
        "the probe needs a scrolling result set"
    );
    let expanded = area(&h);
    let input = h
        .get_by_role_and_label(Role::TextInput, &ct_i18n::tr("palette-placeholder"))
        .rect();
    let result_room = expanded.bottom() - input.bottom();
    assert!(
        result_room >= 380.0,
        "many results must regain the available 380px list instead of the remembered two-row height: window={size:?}, short={short:?}, expanded={expanded:?}, input={input:?}"
    );
    assert!(
        h.ctx.content_rect().contains_rect(expanded),
        "expanded palette must stay inside viewport: {expanded:?}"
    );
    let middle = h
        .get_by_role_and_label(Role::Button, &ui::speed::commands::Command::Four.label())
        .rect();
    assert!(
        expanded.contains_rect(middle),
        "the sixth speed preset should be visible without scrolling: {middle:?}"
    );

    query(&mut h, "Reset properties");
    assert!(area(&h).height() < 160.0, "a short query must shrink again");
    query(&mut h, "no-match-xyzqv");
    assert!(ui::palette::matches(h.state().as_ref().unwrap(), "no-match-xyzqv").is_empty());
    assert!(
        area(&h).height() < 160.0,
        "no-results message must not reserve a tall list"
    );
    assert!(h.ctx.content_rect().contains_rect(area(&h)));
    assert!(!h.state().as_ref().unwrap().doc.is_dirty());
}

#[test]
fn single_then_many_results_expand_at_desktop_size() {
    check(egui::vec2(1440.0, 900.0));
}

#[test]
fn single_then_many_results_expand_without_overflowing_minimum_window() {
    check(egui::vec2(960.0, 600.0));
}
