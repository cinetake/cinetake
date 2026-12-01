//! Actual application menu hover, popup ownership and closure through egui input.
use super::*;
use egui::accesskit::{Role, Toggled};

const MENUS: [&str; 6] = [
    "menu-file",
    "menu-edit",
    "menu-view",
    "menu-clip",
    "menu-export",
    "menu-help",
];

fn hover(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let center = h
        .get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
        .rect()
        .center();
    h.hover_at(center);
    h.run_idle();
}

fn click(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
        .click();
    h.run_idle();
}

fn present(h: &Harness<'static, Option<EditorApp>>, menu: usize) {
    let label = match menu {
        0 => ct_i18n::tr("menu-recent-projects"),
        1 => Action::SelectAll.label(),
        2 => Action::ToggleTheme.label(),
        3 => Action::SpeedUp.label(),
        4 => Action::BatchExport.label(),
        5 => Action::About.label(),
        _ => unreachable!(),
    };
    assert!(
        h.query_by_label_contains(&label).is_some(),
        "expected content of {}",
        MENUS[menu]
    );
    assert!(egui::Popup::is_any_open(&h.ctx));
}

fn selected(h: &Harness<'static, Option<EditorApp>>, expected: Option<usize>) {
    for (index, key) in MENUS.iter().enumerate() {
        let label = ct_i18n::tr(key);
        let node = h.get_by_role_and_label(Role::Button, &label);
        assert_eq!(
            node.accesskit_node().toggled(),
            Some(if expected == Some(index) {
                Toggled::True
            } else {
                Toggled::False
            }),
            "active header {key}"
        );
    }
}

fn closed(h: &mut Harness<'static, Option<EditorApp>>) {
    assert!(!egui::Popup::is_any_open(&h.ctx));
    for key in MENUS {
        hover(h, key);
        assert!(
            !egui::Popup::is_any_open(&h.ctx),
            "closed menu must not open on hover over {key}"
        );
    }
}

pub fn switching_flow() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let original = app(&mut h).root_project().to_json(None).unwrap();
    let history = app(&mut h).doc.editor.undo_id();
    closed(&mut h);
    click(&mut h, "menu-file");
    present(&h, 0);
    // First regression oracle: the old MenuBar remains on File after this hover.
    hover(&mut h, "menu-edit");
    present(&h, 1);
    selected(&h, Some(1));
    for next in [5, 0, 4, 2, 3, 1, 0] {
        hover(&mut h, MENUS[next]);
        present(&h, next);
        selected(&h, Some(next));
    }
    // A sub-menu must still work and must not trap the main-menu hover route.
    hover(&mut h, "menu-view");
    h.get_by_label_contains(&ct_i18n::tr("menu-language"))
        .hover();
    h.run_idle();
    h.get_by_label(Language::German.native_name());
    hover(&mut h, "menu-file");
    present(&h, 0);
    selected(&h, Some(0));
    assert!(h.query_by_label(Language::German.native_name()).is_none());

    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        h.key_press(Key::Escape);
        h.run_idle();
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        click(&mut h, "menu-file");
        hover(&mut h, "menu-view");
        present(&h, 2);
        // Move into the popup: active highlighting must persist without hover.
        let inside = h
            .get_by_label_contains(&Action::ToggleTheme.label())
            .rect()
            .center();
        h.hover_at(inside);
        h.run_idle();
        selected(&h, Some(2));
        screenshot(&mut h, &format!("phase13-main-menu-hover-{suffix}"));
    }
    h.key_press(Key::Escape);
    h.run_idle();
    closed(&mut h);
    selected(&h, None);
    assert_eq!(app(&mut h).root_project().to_json(None).unwrap(), original);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
}

pub fn closing_and_keyboard_flow() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    click(&mut h, "menu-help");
    present(&h, 5);
    click(&mut h, "menu-help");
    closed(&mut h);
    click(&mut h, "menu-file");
    h.key_press(Key::Escape);
    h.run_idle();
    closed(&mut h);
    click(&mut h, "menu-file");
    let y = h
        .get_by_role_and_label(Role::Button, &ct_i18n::tr("menu-file"))
        .rect()
        .center()
        .y;
    let outside = egui::pos2(1_300.0, y);
    h.hover_at(outside);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: outside,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run_idle();
    closed(&mut h);

    // Keyboard and accessibility activation retain Popup::menu's normal route.
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("menu-file"))
        .focus();
    h.run_idle();
    h.key_press(Key::Enter);
    h.run_idle();
    present(&h, 0);
    h.key_press(Key::Escape);
    h.run_idle();
    closed(&mut h);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("menu-help"))
        .click_accesskit();
    h.run_idle();
    present(&h, 5);
    h.key_press(Key::Escape);
    h.run_idle();
    closed(&mut h);

    // Closing through an actual action also clears hover navigation.
    let tools = app(&mut h).settings.show_tools;
    click(&mut h, "menu-view");
    h.get_by_label_contains(&Action::ToggleTools.label())
        .click();
    h.run_idle();
    assert_eq!(app(&mut h).settings.show_tools, !tools);
    closed(&mut h);
    app(&mut h).state.run(Action::ToggleTools);
    h.run_idle();
}

pub fn unrelated_popup_flow() {
    let directory = tempfile::tempdir().unwrap();
    let picture = directory.path().join("owned-menu-control.png");
    image::RgbaImage::from_pixel(16, 16, image::Rgba([30, 160, 220, 255]))
        .save(&picture)
        .unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).import_files(vec![picture]);
    run_until(&mut h, |app| {
        app.root_project().media.len() == 1 && !app.media.is_busy()
    });
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, &ct_i18n::tr("media-filter"))
        .click();
    h.run_idle();
    assert!(egui::Popup::is_any_open(&h.ctx));
    hover(&mut h, "menu-file");
    assert!(
        h.query_by_label_contains(&ct_i18n::tr("menu-recent-projects"))
            .is_none(),
        "a media combo must not activate main-menu hover switching"
    );
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "hover must preserve the unrelated popup"
    );
    h.key_press(Key::Escape);
    h.run_idle();
    closed(&mut h);
    drop(h);
    directory.close().unwrap();
}
