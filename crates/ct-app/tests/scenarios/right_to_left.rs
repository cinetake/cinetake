//! G1b: Arabic, Hebrew and Persian mirror the shell; Hindi shows Devanagari UI text.
//!
//! Screenshots for review go to `target/ui-screens/g1b/`.
use super::*;
use ct_model::{Annotation, BackgroundKind, Clip, ClipSource, Time, Timeline};
use egui::accesskit::Role;
use egui_phosphor::regular as icon;

fn shot(h: &mut Harness<'static, Option<EditorApp>>, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-screens/g1b");
    std::fs::create_dir_all(&dir).unwrap();
    screenshot(h, &format!("g1b/{name}"));
}

fn panel_rect(h: &Harness<'static, Option<EditorApp>>, id: &str) -> egui::Rect {
    egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new(id))
        .unwrap_or_else(|| panic!("panel {id} is shown"))
        .outer_rect
}

/// Side panels sit at the reading start (tools) and end (properties).
fn assert_shell_direction(h: &mut Harness<'static, Option<EditorApp>>, rtl: bool) {
    let screen = h.ctx.viewport_rect();
    let tools = panel_rect(h, "tool_tabs");
    let properties = panel_rect(h, "properties");
    assert_eq!(tools.center().x > screen.center().x, rtl, "tool tabs side");
    assert_eq!(
        properties.center().x < screen.center().x,
        rtl,
        "properties side"
    );
    // The main menu starts at the reading start.
    let file = h
        .get_by_role_and_label(Role::Button, &ct_i18n::tr("menu-file"))
        .rect();
    let edit = h
        .get_by_role_and_label(Role::Button, &ct_i18n::tr("menu-edit"))
        .rect();
    assert_eq!(file.center().x > edit.center().x, rtl, "menu order");
    // Export ends the toolbar row: right edge, or left edge right to left.
    let export = h
        .get_by_role_and_label(
            Role::Button,
            &format!("{}  {}", icon::EXPORT, ct_i18n::tr("toolbar-export")),
        )
        .rect();
    assert_eq!(export.center().x < screen.center().x, rtl, "export side");
    // The timeline keeps its left-to-right time axis: the transport stays usable.
    let transport = panel_rect(h, "transport");
    let start = h.get_by_label_contains(&Action::GotoStart.label()).rect();
    let end = h.get_by_label_contains(&Action::GotoEnd.label()).rect();
    assert!(transport.contains_rect(start) && transport.contains_rect(end));
    assert!(
        start.center().x < end.center().x,
        "transport stays left to right"
    );
}

fn fixture(h: &mut Harness<'static, Option<EditorApp>>) {
    app(h)
        .edit("Right-to-left fixture", |project| {
            project.timeline = Timeline::with_tracks(4);
            let mut background = ct_app::ui::backgrounds::preset(BackgroundKind::Waves);
            background.colors = [[12, 24, 40, 255], [26, 82, 94, 255], [116, 188, 170, 255]];
            project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(12.0),
                    ClipSource::Background(background),
                    Time::ZERO,
                    None,
                ),
            )?;
            for (track, content, size, y) in [
                (1, "تسجيلك.\nلمستك الأخيرة.", 88.0, -120.0),
                (2, "سجّل  /  قصّ  /  شارك (Cinetake 2026)", 36.0, 110.0),
                (3, "हिन्दी पाठ · বাংলা · தமிழ்", 36.0, 220.0),
            ] {
                let mut text = Annotation::text(content);
                text.size = [1500.0, 300.0];
                text.text.as_mut().unwrap().size = size;
                text.text.as_mut().unwrap().bold = track == 1;
                let mut clip = Clip::new(
                    Time::ZERO,
                    Time::from_seconds(12.0),
                    ClipSource::Annotation(Box::new(text)),
                    Time::ZERO,
                    None,
                );
                clip.transform.position.value = [0.0, y];
                project.timeline.insert_clip(track, clip)?;
            }
            Ok(())
        })
        .unwrap();
    app(h).state.timeline.pixels_per_second = 85.0;
}

pub fn flow() {
    let mut h = harness(Language::Arabic, ThemeChoice::Dark);
    h.run_idle();
    fixture(&mut h);
    let ctx = h.ctx.clone();
    assert_eq!(ct_i18n::language(), Language::Arabic);

    // Workspace in both themes, with English for comparison.
    for (theme, suffix) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")] {
        app(&mut h).set_theme(&ctx, theme);
        for language in [Language::Arabic, Language::English] {
            app(&mut h).set_language(&ctx, Some(language));
            h.set_size(egui::vec2(1440.0, 900.0));
            h.run_idle();
            h.run_idle();
            assert_shell_direction(&mut h, language.is_rtl());
            shot(&mut h, &format!("workspace-{suffix}-{}", language.code()));
        }
    }
    app(&mut h).set_theme(&ctx, ThemeChoice::Dark);
    app(&mut h).set_language(&ctx, Some(Language::Arabic));
    assert_eq!(app(&mut h).settings.language, Some(Language::Arabic));

    // Narrow window: the mirrored header keeps record and export reachable.
    h.set_size(egui::vec2(960.0, 600.0));
    h.run_idle();
    h.run_idle();
    assert_shell_direction(&mut h, true);
    let screen = h.ctx.viewport_rect();
    for (glyph, key) in [
        (icon::RECORD, "toolbar-record"),
        (icon::EXPORT, "toolbar-export"),
    ] {
        let label = format!("{glyph}  {}", ct_i18n::tr(key));
        assert!(screen.contains_rect(h.get_by_role_and_label(Role::Button, &label).rect()));
    }
    shot(&mut h, "workspace-narrow-ar");
    h.set_size(egui::vec2(1440.0, 900.0));
    h.run_idle();

    // The file menu drops down under its title and aligns to the right.
    let file = h
        .get_by_role_and_label(Role::Button, &ct_i18n::tr("menu-file"))
        .rect();
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("menu-file"))
        .click();
    h.run_idle();
    let recent = h
        .get_by_label_contains(&ct_i18n::tr("menu-recent-projects"))
        .rect();
    assert!(
        (recent.right() - file.right()).abs() < 24.0,
        "menu aligns to its title's right edge: {recent:?} / {file:?}"
    );
    shot(&mut h, "menu-file-ar");
    h.key_press(Key::Escape);
    h.run_idle();

    // A selected clip fills the mirrored properties panel.
    let clip = app(&mut h).project().timeline.tracks[1].clips[0].id;
    app(&mut h).state.selection = vec![clip];
    h.run_idle();
    h.run_idle();
    shot(&mut h, "properties-ar");
    // Indic text in the timeline, the preview and the text field of the properties.
    let indic = app(&mut h).project().timeline.tracks[3].clips[0].id;
    app(&mut h).state.selection = vec![indic];
    h.run_idle();
    h.run_idle();
    h.run_idle();
    let font = egui::FontId::proportional(14.0);
    assert!(
        h.ctx
            .fonts_mut(|fonts| "हबத".chars().all(|c| fonts.has_glyph(&font, c))),
        "visible Indic text loads its fonts"
    );
    shot(&mut h, "indic-text-ar");
    app(&mut h).state.selection.clear();
    h.run_idle();

    for (action, name) in [
        (Action::Export, "export-dialog-ar"),
        (Action::About, "about-ar"),
        (Action::GoToTime, "goto-time-ar"),
    ] {
        app(&mut h).state.run(action);
        h.run_idle();
        h.run_idle();
        shot(&mut h, name);
        h.key_press(Key::Escape);
        h.run_idle();
        h.run_idle();
    }

    // Preferences with the language list open: every language shows its own name.
    app(&mut h).state.run(Action::Preferences);
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, &ct_i18n::tr("prefs-language"))
        .click();
    h.run_idle();
    h.run_idle();
    for language in Language::ALL {
        h.get_by_label(language.native_name());
    }
    shot(&mut h, "preferences-language-ar");
    h.key_press(Key::Escape);
    h.run_idle();
    h.key_press(Key::Escape);
    h.run_idle();
    h.run_idle();

    // Hebrew and Persian use the same mirrored shell.
    for language in [Language::Hebrew, Language::Persian] {
        let code = language.code();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        h.run_idle();
        assert_eq!(ct_i18n::language(), language);
        assert_shell_direction(&mut h, true);
        shot(&mut h, &format!("workspace-dark-{code}"));

        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("menu-file"))
            .click();
        h.run_idle();
        h.get_by_label_contains(&ct_i18n::tr("menu-recent-projects"));
        shot(&mut h, &format!("menu-file-{code}"));
        h.key_press(Key::Escape);
        h.run_idle();

        app(&mut h).state.selection = vec![clip];
        h.run_idle();
        h.run_idle();
        shot(&mut h, &format!("properties-{code}"));
        app(&mut h).state.selection.clear();
        h.run_idle();

        app(&mut h).state.run(Action::Export);
        h.run_idle();
        h.run_idle();
        shot(&mut h, &format!("export-dialog-{code}"));
        h.key_press(Key::Escape);
        h.run_idle();
        h.run_idle();
    }

    // Hindi reads left to right; its Devanagari UI text needs the Indic fonts at once.
    app(&mut h).set_language(&ctx, Some(Language::Hindi));
    h.run_idle();
    h.run_idle();
    assert_eq!(ct_i18n::language(), Language::Hindi);
    assert_shell_direction(&mut h, false);
    let font = egui::FontId::proportional(14.0);
    assert!(
        h.ctx.fonts_mut(|fonts| fonts.has_glyph(&font, 'ह')),
        "the Hindi UI has its Devanagari font"
    );
    for (theme, suffix) in [(ThemeChoice::Light, "light"), (ThemeChoice::Dark, "dark")] {
        app(&mut h).set_theme(&ctx, theme);
        h.run_idle();
        h.run_idle();
        shot(&mut h, &format!("workspace-{suffix}-hi"));
    }
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("menu-file"))
        .click();
    h.run_idle();
    h.get_by_label_contains(&ct_i18n::tr("menu-recent-projects"));
    shot(&mut h, "menu-file-hi");
    h.key_press(Key::Escape);
    h.run_idle();
    app(&mut h).state.selection = vec![clip];
    h.run_idle();
    h.run_idle();
    shot(&mut h, "properties-hi");
    app(&mut h).state.selection.clear();
    h.run_idle();
    for (action, name) in [
        (Action::Export, "export-dialog-hi"),
        (Action::Preferences, "preferences-hi"),
    ] {
        app(&mut h).state.run(action);
        h.run_idle();
        h.run_idle();
        shot(&mut h, name);
        h.key_press(Key::Escape);
        h.run_idle();
        h.run_idle();
    }

    // Switching back to English mirrors the shell back without a restart.
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    h.run_idle();
    assert_shell_direction(&mut h, false);
}
