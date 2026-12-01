use super::*;

fn set_name(h: &mut Harness<'static, Option<EditorApp>>, name: &str) {
    h.get_by_label("Library asset name").click();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("Library asset name").type_text(name);
    h.run_idle();
}

pub fn flow() {
    use ct_app::asset_library::{AssetKind, AssetLibrary};
    use ct_app::ui::{groups, tools::Tool};
    use ct_model::project_theme::ThemePreset;
    use ct_model::{Annotation, Time};

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("templates-smoke-{stamp}"));
    let store = AssetLibrary::new(root.clone());
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).state.active_tool = Tool::Library;
    app(&mut h).settings.show_tools = true;
    app(&mut h).state.library.root = Some(root.clone());
    h.run_idle();
    set_name(&mut h, "Blank starter");
    h.get_by_label("Save project template").click();
    h.run_idle();
    run_until(&mut h, |a| !a.state.library.is_saving());
    let blank = store
        .scan()
        .unwrap()
        .entries
        .into_iter()
        .find(|e| e.name == "Blank starter")
        .unwrap();
    assert_eq!(blank.kind, AssetKind::Template);
    assert_eq!(store.load(&blank.id).unwrap().timeline.end(), Time::ZERO);
    assert!(
        !app(&mut h).doc.is_dirty(),
        "saving a blank template does not edit the document"
    );

    app(&mut h)
        .add_annotation(Annotation::text("Root title"), Some(0), Time::ZERO)
        .unwrap();
    let nested = app(&mut h)
        .add_annotation(Annotation::text("Inside group"), Some(1), Time::ZERO)
        .unwrap();
    let group = app(&mut h)
        .edit("Template group fixture", |p| {
            p.timeline.group_clips(&[nested])
        })
        .unwrap();
    app(&mut h)
        .edit_root("Template project settings", |p| {
            p.settings.canvas = [1280, 720];
            p.timeline.add_marker(Time::from_seconds(1.0), "Chapter");
            p.timeline.captions.add(
                Time::from_seconds(1.0),
                Time::from_seconds(3.0),
                "Root caption".into(),
            );
            p.apply_theme(ThemePreset::Ember.theme()).unwrap();
            Ok(())
        })
        .unwrap();
    groups::open(app(&mut h), group);
    app(&mut h).state.selection.clear();
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let undo_before = app(&mut h).doc.editor.undo_id();
    set_name(&mut h, "Lesson starter");
    h.get_by_label("Save project template").click();
    h.run_idle();
    run_until(&mut h, |a| !a.state.library.is_saving());
    let entry = store
        .scan()
        .unwrap()
        .entries
        .into_iter()
        .find(|e| e.name == "Lesson starter")
        .unwrap();
    let saved = store.load(&entry.id).unwrap();
    assert_eq!(
        saved, before,
        "saving from a group tab captures the complete root, captions, settings and theme"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo_before);
    let project_path = root
        .join(&entry.id)
        .join(format!("project.{}", ct_brand::PROJECT_EXT));
    let asset_bytes = std::fs::read(&project_path).unwrap();
    let manifest_path = root.join(&entry.id).join("manifest.json");
    let manifest_bytes = std::fs::read(&manifest_path).unwrap();

    h.get_by_label("New project from template").click();
    h.run_idle();
    assert!(app(&mut h).state.pending.is_some());
    h.get_by_label("Cancel").click();
    h.run_idle();
    assert!(app(&mut h).state.pending.is_none());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.path(), [group]);

    h.get_by_label("New project from template").click();
    h.run_idle();
    h.get_by_label("Don’t Save").click();
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &saved);
    assert!(app(&mut h).doc.path.is_none());
    assert!(app(&mut h).doc.is_dirty());
    assert!(!app(&mut h).doc.editor.can_undo());
    assert!(app(&mut h).doc.editor.path().is_empty());
    app(&mut h).state.library.root = Some(root.clone());
    app(&mut h).state.library.refresh();
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Lesson starter")
        .click();
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10b-templates-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    app(&mut h)
        .add_annotation(
            Annotation::text("Independent edit"),
            None,
            Time::from_seconds(6.0),
        )
        .unwrap();
    assert_eq!(std::fs::read(&project_path).unwrap(), asset_bytes);
    assert_eq!(std::fs::read(&manifest_path).unwrap(), manifest_bytes);
    assert_eq!(
        store.load(&entry.id).unwrap(),
        saved,
        "using and editing a template never changes the library entry"
    );

    h.get_by_role_and_label(egui::accesskit::Role::Button, "Blank starter")
        .click();
    h.run_idle();
    h.get_by_label("New project from template").click();
    h.run_idle();
    h.get_by_label("Don’t Save").click();
    h.run_idle();
    assert_eq!(app(&mut h).root_project().timeline.end(), Time::ZERO);
    assert!(app(&mut h).doc.is_dirty());
    assert!(!app(&mut h).doc.editor.can_undo());
}
