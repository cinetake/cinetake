//! Actual controls and searched palette rows must perform the same operations.
use super::*;
use ct_app::palette_commands::Command;
use ct_app::ui::canvas::{CanvasMode, CanvasZoom, commands::Command as Canvas};
use ct_app::ui::media_bin::commands::Command as Media;
use egui::accesskit::Role;

/// Find the result inside the search field's nearest result-bearing container.
/// Background controls retain their accessibility nodes while the modal is open.
pub(super) fn palette_row<'a>(
    h: &'a Harness<'static, Option<EditorApp>>,
    label: &str,
) -> egui_kittest::Node<'a> {
    let query_label = ct_i18n::tr("palette-placeholder");
    let mut fields: Vec<_> = h
        .get_all_by_role(Role::TextInput)
        .filter(|node| node.accesskit_node().label().as_deref() == Some(query_label.as_str()))
        .collect();
    assert_eq!(fields.len(), 1, "one command-palette search field");
    let mut container = fields.pop().unwrap();
    while let Some(parent) = container.parent() {
        let mut matches: Vec<_> = parent
            .query_all_by_role(Role::Button)
            .filter(|node| node.accesskit_node().label().as_deref() == Some(label))
            .collect();
        if !matches.is_empty() {
            assert_eq!(
                matches.len(),
                1,
                "one matching command within the palette: {label}"
            );
            return matches.pop().unwrap();
        }
        container = parent;
    }
    panic!("no command-palette result named {label}");
}

fn open_palette(h: &mut Harness<'static, Option<EditorApp>>, command: Command) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(h).state.palette.as_mut().unwrap().query = command.label();
    h.run_idle();
}

fn run_palette(h: &mut Harness<'static, Option<EditorApp>>, command: Command) {
    assert!(
        command.enabled(app(h)),
        "enabled palette command {command:?}"
    );
    open_palette(h, command);
    palette_row(h, &command.label()).click();
    h.run_idle();
}

fn undo(h: &mut Harness<'static, Option<EditorApp>>) {
    app(h).state.run(Action::Undo);
    h.run_idle();
}

pub fn canvas_flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let untouched = app(&mut h).root_project().clone();
    let undo_id = app(&mut h).doc.editor.undo_id();
    h.get_by_role_and_label(Role::Button, "Pan").click();
    h.run_idle();
    let toolbar_mode = app(&mut h).state.canvas.mode;
    h.get_by_role_and_label(Role::Button, "Select").click();
    h.run_idle();
    run_palette(&mut h, Command::Canvas(Canvas::Mode(CanvasMode::Pan)));
    assert_eq!(app(&mut h).state.canvas.mode, toolbar_mode);
    h.get_by_role_and_label(Role::ComboBox, "Zoom").click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "150 %").click();
    h.run_idle();
    let toolbar_zoom = app(&mut h).state.canvas.zoom;
    run_palette(&mut h, Command::Canvas(Canvas::Zoom(CanvasZoom::Fit)));
    run_palette(
        &mut h,
        Command::Canvas(Canvas::Zoom(CanvasZoom::Percent(150))),
    );
    assert_eq!(app(&mut h).state.canvas.zoom, toolbar_zoom);
    for (key, command) in [
        ("canvas-safe-areas", Canvas::ToggleSafeAreas),
        ("canvas-snap-guides", Canvas::ToggleSnapGuides),
    ] {
        let before = (
            app(&mut h).state.canvas.safe_areas,
            app(&mut h).state.canvas.snap_guides,
        );
        h.get_by_label(&ct_i18n::tr(key)).click();
        h.run_idle();
        run_palette(&mut h, Command::Canvas(command));
        assert_eq!(
            (
                app(&mut h).state.canvas.safe_areas,
                app(&mut h).state.canvas.snap_guides
            ),
            before
        );
    }
    assert_eq!(app(&mut h).root_project(), &untouched);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo_id);
    let id = app(&mut h)
        .edit("Crop fixture", |project| {
            let mut clip = ct_model::Clip::new(
                ct_model::Time::ZERO,
                ct_model::Time::from_seconds(3.0),
                ct_model::ClipSource::Color([60, 150, 210, 255]),
                ct_model::Time::ZERO,
                None,
            );
            clip.transform.crop.value = [0.1, 0.2, 0.1, 0.0];
            project.timeline.insert_clip(0, clip)
        })
        .unwrap();
    app(&mut h).state.selection = vec![id];
    run_palette(&mut h, Command::Canvas(Canvas::Zoom(CanvasZoom::Fit)));
    h.get_by_role_and_label(Role::Button, "Crop").click();
    h.run_idle();
    let cropped = app(&mut h).root_project().clone();
    h.get_by_role_and_label(Role::Button, "Reset crop").click();
    h.run_idle();
    let reset = app(&mut h).root_project().clone();
    assert_ne!(reset, cropped);
    undo(&mut h);
    assert_eq!(app(&mut h).root_project(), &cropped);
    run_palette(&mut h, Command::Canvas(Canvas::ResetCrop));
    assert_eq!(app(&mut h).root_project(), &reset);
    undo(&mut h);
    assert_eq!(app(&mut h).root_project(), &cropped);
    app(&mut h).edit("Lock crop", |project| {
        project.timeline.tracks[0].locked = true;
        Ok(())
    });
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        let command = Command::Canvas(Canvas::ResetCrop);
        open_palette(&mut h, command);
        assert!(
            palette_row(&h, &command.label())
                .accesskit_node()
                .is_disabled()
        );
        screenshot(&mut h, &format!("block3c-palette-canvas-{suffix}"));
        h.key_press(Key::Escape);
        h.run_idle();
    }
}

fn menu(h: &mut Harness<'static, Option<EditorApp>>, name: &str, command: Media, glyph: &str) {
    h.get_by_role_and_label(Role::Button, name).scroll_to_me();
    h.run_idle();
    let pos = h.get_by_role_and_label(Role::Button, name).rect().center();
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &format!("{glyph}  {}", command.label()))
        .click();
    h.run_idle();
}

pub fn media_flow() {
    let video = generate_fixture(
        "block3c-palette-media.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=red:s=160x90:r=10:d=2",
            "-c:v",
            "ffv1",
        ],
    );
    let name = "block3c-palette-media.mkv";
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![video.clone()]);
    run_until(&mut h, |app| {
        !app.media.is_busy() && app.root_project().media.len() == 1
    });
    h.run_idle();
    let id = app(&mut h).root_project().media[0].id;
    h.get_by_role_and_label(Role::Button, name).click();
    h.run_idle();
    let imported = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    h.get_by_role_and_label(Role::ComboBox, "Filter media")
        .click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Video").click();
    h.run_idle();
    let filter = app(&mut h).state.media_browser.filter;
    run_palette(
        &mut h,
        Command::Media(Media::Filter(ct_app::media_browser::Filter::All)),
    );
    run_palette(
        &mut h,
        Command::Media(Media::Filter(ct_app::media_browser::Filter::Video)),
    );
    assert_eq!(app(&mut h).state.media_browser.filter, filter);
    h.get_by_role_and_label(Role::ComboBox, "Sort media")
        .click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Name").click();
    h.run_idle();
    let sort = app(&mut h).state.media_browser.sort;
    run_palette(
        &mut h,
        Command::Media(Media::Sort(ct_app::media_browser::Sort::Duration)),
    );
    run_palette(
        &mut h,
        Command::Media(Media::Sort(ct_app::media_browser::Sort::Name)),
    );
    assert_eq!(app(&mut h).state.media_browser.sort, sort);
    h.get_by_label("Reverse order").click();
    h.run_idle();
    assert!(app(&mut h).state.media_browser.reverse);
    run_palette(&mut h, Command::Media(Media::ReverseSort));
    assert!(!app(&mut h).state.media_browser.reverse);
    menu(&mut h, name, Media::Preview, egui_phosphor::regular::PLAY);
    run_until(&mut h, |app| {
        app.preview
            .as_ref()
            .is_some_and(|preview| preview.player().current_frame().is_some())
    });
    let shown = app(&mut h)
        .preview
        .as_ref()
        .unwrap()
        .player()
        .current_frame()
        .unwrap()
        .0
        .rgba
        .clone();
    assert!(shown[0] > 200 && shown[1] < 30 && shown[2] < 30);
    h.get_by_label("Close Preview").click();
    h.run_idle();
    run_palette(&mut h, Command::Media(Media::Preview));
    run_until(&mut h, |app| {
        app.preview
            .as_ref()
            .is_some_and(|preview| preview.player().current_frame().is_some())
    });
    assert_eq!(
        app(&mut h)
            .preview
            .as_ref()
            .unwrap()
            .player()
            .current_frame()
            .unwrap()
            .0
            .rgba,
        shown
    );
    run_palette(&mut h, Command::Canvas(Canvas::ClosePreview));
    assert!(app(&mut h).preview.is_none());
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    menu(
        &mut h,
        name,
        Media::AddToTimeline,
        egui_phosphor::regular::PLUS,
    );
    let inserted = app(&mut h).root_project().clone();
    assert_eq!(
        inserted
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .count(),
        1
    );
    undo(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    run_palette(&mut h, Command::Media(Media::AddToTimeline));
    assert_eq!(app(&mut h).root_project(), &inserted);
    undo(&mut h);
    menu(&mut h, name, Media::Remove, egui_phosphor::regular::TRASH);
    assert!(app(&mut h).root_project().media.is_empty());
    assert!(video.is_file());
    undo(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    // Undo restores the entry, not its view selection. Reveal the tile before
    // the real pointer click: the drawer can clip its center below the gallery.
    h.get_by_role_and_label(Role::Button, name).scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, name).click();
    h.run_idle();
    assert_eq!(app(&mut h).state.selected_media, Some(id));
    run_palette(&mut h, Command::Media(Media::Remove));
    assert!(app(&mut h).root_project().media.is_empty());
    undo(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h).state.selected_media = Some(id);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        let command = Command::Media(Media::AddToTimeline);
        open_palette(&mut h, command);
        assert!(
            !palette_row(&h, &command.label())
                .accesskit_node()
                .is_disabled()
        );
        screenshot(&mut h, &format!("block3c-palette-media-{suffix}"));
        h.key_press(Key::Escape);
        h.run_idle();
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    app(&mut h)
        .edit_root("Missing original", |project| {
            project.media[0].path = video.with_file_name("block3c-missing-original.mkv");
            Ok(())
        })
        .unwrap();
    h.run_idle();
    let missing = app(&mut h).root_project().clone();
    let relink = Command::Media(Media::Relink);
    open_palette(&mut h, relink);
    assert!(
        !palette_row(&h, &relink.label())
            .accesskit_node()
            .is_disabled()
    );
    h.key_press(Key::Escape);
    h.run_idle();
    // Native file selection is the offscreen boundary; the selected file then
    // enters the same asynchronous probe/apply path as the palette command.
    ct_app::media_replace::begin(&ctx, app(&mut h), id, video.clone());
    run_until(&mut h, |app| !app.state.media_replace.is_busy());
    assert!(!Media::Remove.enabled(app(&mut h)));
    assert!(!Media::Replace.enabled(app(&mut h)));
    h.get_by_label("Remove cursor data").click();
    h.run_idle();
    h.get_by_label("Apply replacement").click();
    run_until(&mut h, |app| !app.state.media_replace.is_open());
    assert_eq!(app(&mut h).root_project().media[0].id, id);
    assert_eq!(app(&mut h).root_project().media[0].path, video);
    run_palette(&mut h, Command::Media(Media::Preview));
    run_until(&mut h, |app| {
        app.preview
            .as_ref()
            .is_some_and(|preview| preview.player().current_frame().is_some())
    });
    assert_eq!(
        app(&mut h)
            .preview
            .as_ref()
            .unwrap()
            .player()
            .current_frame()
            .unwrap()
            .0
            .rgba,
        shown
    );
    run_palette(&mut h, Command::Canvas(Canvas::ClosePreview));
    undo(&mut h);
    assert_eq!(
        app(&mut h).root_project(),
        &missing,
        "relink remains one root undo"
    );
}
