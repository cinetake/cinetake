//! Runtime locale acceptance through real keyboard input and modern UI surfaces.
//!
//! The caller holds the existing `UI_SCENARIOS` mutex. The harness has no settings
//! path, so language commands cannot change the user's saved preferences.
use super::*;
use ct_app::palette_commands::{Command, Entry};
use ct_app::ui::camera::Command as Camera;
use ct_app::ui::menu_bar::commands::Command as Menu;
use egui::accesskit::Role;

/// Enter the translated label through the focused search field, then activate
/// the uniquely named result with Enter. Do not mutate PaletteState::query.
fn run_command(h: &mut Harness<'static, Option<EditorApp>>, command: Command) {
    let label = command.label();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    assert!(app(h).state.palette.is_some(), "palette opens for {label}");
    h.event(egui::Event::Text(label.clone()));
    h.run_idle();
    assert_eq!(app(h).state.palette.as_ref().unwrap().query, label);
    let row = super::palette_canvas_media::palette_row(h, &label);
    assert!(
        !row.accesskit_node().is_disabled(),
        "enabled result {label}"
    );
    let row_rect = row.rect();
    assert!(
        h.ctx.viewport_rect().contains_rect(row_rect),
        "searched command must remain on screen: {label}: {row_rect:?}"
    );
    let results = ct_app::ui::palette::matches(app(h), &label);
    assert!(
        matches!(results.first(), Some(Entry::Command(found)) if *found == command),
        "exact localized search selects the intended operation: {label}"
    );
    assert_eq!(app(h).state.palette.as_ref().unwrap().selected, 0);
    h.key_press(Key::Enter);
    h.run_idle();
    assert!(app(h).state.palette.is_none(), "Enter dispatches {label}");
}

fn assert_translated_messages(language: Language) {
    let local = ct_i18n::message_ids(language);
    let english = ct_i18n::Translator::new(Language::English);
    for key in [
        "camera-title",
        "camera-enable",
        "camera-hint",
        "camera-overview",
        "project-format-title",
        "project-format-description",
        "project-format-timing-hint",
    ] {
        assert!(
            local.contains(key),
            "{} must provide {key}; English fallback cannot satisfy acceptance",
            language.code()
        );
        let text = ct_i18n::tr(key);
        assert!(!text.trim().is_empty());
        assert_ne!(text, key, "a message ID is not a translated label");
        if language != Language::English {
            assert_ne!(
                text,
                english.format(key, None),
                "{} must translate the prose message {key}",
                language.code()
            );
        }
    }
}

/// Check the same proportional font family used by the visible UI, not just the
/// accessibility string. A missing system CJK font is an explicit acceptance
/// failure on that host, not silently accepted replacement-box screenshots.
/// This does not claim typographic or native-speaker review of every sentence.
fn assert_ui_glyphs(h: &Harness<'static, Option<EditorApp>>, language: Language) {
    let mut text = [
        "camera-title",
        "camera-clip-zoom",
        "camera-enable",
        "camera-hint",
        "camera-overview",
        "camera-center-x",
        "camera-center-y",
        "camera-zoom",
        "camera-percent-suffix",
        "camera-previous-key",
        "camera-add-key",
        "camera-next-key",
        "camera-easing",
        // The unanimated fixture shows this selected easing, with the menu closed.
        "behavior-linear",
        "camera-reset",
        "camera-remove",
        "camera-tracks",
        "camera-captions-follow",
        "project-format-title",
        "project-format-description",
        "project-format-preset",
        // The 800x600 fixture does not match a named canvas preset.
        "project-format-custom",
        "project-format-width",
        "project-format-height",
        "project-format-frame-rate",
        "project-format-rate-numerator",
        "project-format-rate-denominator",
        "project-format-timing-hint",
        "project-format-apply",
        "project-format-cancel",
    ]
    .map(ct_i18n::tr)
    .join(" ");
    for (index, track) in h
        .state()
        .as_ref()
        .expect("locale fixture app exists")
        .project()
        .timeline
        .tracks
        .iter()
        .enumerate()
    {
        let name = track
            .name
            .clone()
            .unwrap_or_else(|| ct_i18n::tr!("timeline-track", index = (index + 1) as i64));
        text.push(' ');
        text.push_str(&ct_i18n::tr!("camera-track-follow", name = name));
    }
    let glyphs: std::collections::BTreeSet<_> =
        text.chars().filter(|ch| !ch.is_whitespace()).collect();
    let missing: Vec<_> = h.ctx.fonts_mut(|fonts| {
        let font = egui::FontId::proportional(14.0);
        glyphs
            .into_iter()
            .filter(|ch| !fonts.has_glyph(&font, *ch))
            .collect()
    });
    assert!(
        missing.is_empty(),
        "{} visible UI needs installed glyphs: {missing:?}",
        language.code()
    );
}

fn visible_rect(h: &Harness<'static, Option<EditorApp>>, role: Role, key: &str) -> egui::Rect {
    let label = ct_i18n::tr(key);
    let rect = h.get_by_role_and_label(role, &label).rect();
    assert!(rect.is_positive(), "{key} must have a visible area");
    assert!(
        h.ctx.viewport_rect().contains_rect(rect),
        "{} {key} must fit the viewport: {rect:?}",
        ct_i18n::language().code()
    );
    rect
}

fn assert_camera_layout(h: &Harness<'static, Option<EditorApp>>) {
    let drawer = egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("tool_drawer"))
        .expect("the composition camera opens the actual tool drawer")
        .outer_rect;
    assert!(drawer.is_positive());
    assert!(
        h.ctx.viewport_rect().contains_rect(drawer),
        "the camera drawer must fit the viewport: {drawer:?}"
    );
    let inside_drawer = |key: &str, rect: egui::Rect| {
        assert!(
            drawer.contains_rect(rect),
            "{} {key} must fit the actual camera drawer, not merely the window: {rect:?}, drawer {drawer:?}",
            ct_i18n::language().code()
        );
    };
    for key in ["camera-title", "camera-clip-zoom"] {
        inside_drawer(key, visible_rect(h, Role::Button, key));
    }
    let overview = visible_rect(h, Role::Button, "camera-overview");
    inside_drawer("camera-overview", overview);
    for (role, key) in [
        (Role::Label, "camera-hint"),
        (Role::Label, "camera-center-x"),
        (Role::SpinButton, "camera-center-x"),
        (Role::Label, "camera-center-y"),
        (Role::SpinButton, "camera-center-y"),
        (Role::Label, "camera-zoom"),
        (Role::SpinButton, "camera-zoom"),
    ] {
        let rect = visible_rect(h, role, key);
        inside_drawer(key, rect);
        // This 4:3 fixture fills the drawer width; the overview therefore also
        // bounds the text/controls horizontally, including its scrollbar gutter.
        assert!(
            rect.left() >= overview.left() - 1.0 && rect.right() <= overview.right() + 1.0,
            "{} {key} must fit the camera drawer: {rect:?}, overview {overview:?}",
            ct_i18n::language().code()
        );
    }
    // Lower keyframe/track controls intentionally scroll. This check covers the
    // upper controls expected in this screenshot, not every control at once.
}

fn assert_format_layout(h: &Harness<'static, Option<EditorApp>>) {
    for (role, key) in [
        (Role::Label, "project-format-description"),
        (Role::ComboBox, "project-format-preset"),
        (Role::SpinButton, "project-format-width"),
        (Role::SpinButton, "project-format-height"),
        (Role::ComboBox, "project-format-frame-rate"),
        (Role::Label, "project-format-timing-hint"),
        (Role::Button, "project-format-apply"),
        (Role::Button, "project-format-cancel"),
    ] {
        visible_rect(h, role, key);
    }
}

pub fn flow() {
    use ct_model::{Clip, ClipSource, Time, camera::CompositionCamera};
    // Start elsewhere so even English is exercised as a live language change.
    let mut h = harness(Language::German, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h)
        .edit("Locale layout fixture", |project| {
            project.settings.canvas = [800, 600];
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(5.0),
                ClipSource::Color([35, 130, 230, 255]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.35;
            clip.transform.position.value = [-100.0, -25.0];
            project.timeline.insert_clip(0, clip)
        })
        .unwrap();
    app(&mut h).state.selection.clear();
    h.run_idle();
    let baseline = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();

    for language in Language::ALL {
        // The command label is in the previous language; its target remains the
        // next language's native name. This exercises the real runtime switch.
        run_command(&mut h, Command::Menu(Menu::Language(Some(language))));
        assert_eq!(ct_i18n::language(), language);
        assert_eq!(app(&mut h).settings.language, Some(language));
        assert_eq!(app(&mut h).root_project(), &baseline);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        assert_translated_messages(language);

        run_command(&mut h, Command::Camera(Camera::Enable));
        let mut expected = baseline.clone();
        expected.timeline.camera = Some(CompositionCamera::default());
        assert_eq!(app(&mut h).root_project(), &expected);
        assert!(app(&mut h).state.selection.is_empty());
        assert!(app(&mut h).state.camera.composition);
        assert_eq!(
            app(&mut h).doc.editor.undo_label(),
            Some(ct_i18n::tr("camera-enable").as_str())
        );
        assert_ui_glyphs(&h, language);
        assert_camera_layout(&h);
        screenshot(
            &mut h,
            &format!("block3d-locales-camera-{}", language.code()),
        );

        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &baseline);
        assert_eq!(
            app(&mut h).doc.editor.undo_id(),
            history,
            "one localized command creates exactly one undo step"
        );

        run_command(&mut h, Command::Action(Action::ProjectFormat));
        assert!(app(&mut h).state.project_format.is_open());
        assert_format_layout(&h);
        screenshot(
            &mut h,
            &format!("block3d-locales-format-{}", language.code()),
        );
        h.key_press(Key::Escape);
        h.run_idle();
        assert!(!app(&mut h).state.project_format.is_open());
        assert_eq!(app(&mut h).root_project(), &baseline);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    }

    run_command(
        &mut h,
        Command::Menu(Menu::Language(Some(Language::English))),
    );
    assert_eq!(ct_i18n::language(), Language::English);
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}
