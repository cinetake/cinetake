//! Library reads remain available in locked groups; insertion and effects do not.
use ct_app::{
    EditorApp,
    asset_library::{AssetKind, AssetLibrary, selection},
    palette_commands::{Command, ContextCommand},
    settings::Settings,
    theme::Palette,
    ui::{self, library::LibraryCommand},
};
use ct_model::{Annotation, Clip, ClipSource, Project, Time};
use egui_kittest::kittest::{NodeT, Queryable};

fn locked_scope_rejects(kind: AssetKind, operation: LibraryCommand) {
    let directory = tempfile::tempdir().unwrap();
    let library = AssetLibrary::new(directory.path().join("library"));
    let mut asset = Project::default();
    let duration = Time::from_seconds(2.0);
    let mut clip = Clip::new(
        Time::ZERO,
        duration,
        ClipSource::Color([24, 64, 96, 255]),
        Time::ZERO,
        None,
    );
    clip.effects.shadow = Some(Default::default());
    let source = asset.timeline.insert_clip(0, clip).unwrap();
    // Effect assets use a neutral white carrier, as the real Save Effects command does.
    let asset = selection::capture(&asset, &[source], kind).unwrap();
    assert!(asset.timeline.clips_recursive()[0].effects.shadow.is_some());
    let entry = library.save("Scope reference", kind, &asset).unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let child = app
        .add_annotation(Annotation::text("Nested target"), Some(0), Time::ZERO)
        .unwrap();
    app.state.selection = vec![child];
    ui::groups::group_selection(&mut app);
    let group = app.state.selection[0];
    ui::groups::open(&mut app, group);
    let child = app
        .project()
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .next()
        .unwrap()
        .id;
    app.state.selection = vec![child];
    app.state.library.root = Some(library.root().to_owned());
    app.state.library.selected = Some(entry.id.clone());
    // The real drawer performs its ordinary scan; no private test-only catalog.
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, app| ui::library::show(ui, app, &Palette::DARK), app);
    harness.run();
    let command = Command::Context(ContextCommand::Library(operation));
    assert!(
        command.enabled(harness.state()),
        "positive control: scanned compatible asset"
    );
    let label = operation.label();
    assert!(
        !harness
            .get_by_role_and_label(egui::accesskit::Role::Button, &label)
            .accesskit_node()
            .is_disabled()
    );
    let before = harness.state().root_project().clone();
    let history = harness.state().doc.editor.undo_id();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, &label)
        .click();
    harness.run();
    let visible = harness.state().root_project().clone();
    assert_ne!(
        visible, before,
        "visible operation must perform the actual edit"
    );
    assert!(harness.state_mut().doc.editor.undo());
    assert_eq!(harness.state().root_project(), &before);
    assert_eq!(
        harness.state().doc.editor.undo_id(),
        history,
        "one visible command is one undo"
    );
    harness.state_mut().state.selection = vec![child];
    command.execute(harness.state_mut(), &ctx);
    assert_eq!(
        harness.state().root_project(),
        &visible,
        "palette and visible button must perform the same edit"
    );
    assert!(harness.state_mut().doc.editor.undo());
    assert_eq!(harness.state().root_project(), &before);
    assert_eq!(
        harness.state().doc.editor.undo_id(),
        history,
        "one palette command is one undo"
    );
    harness.state_mut().state.selection = vec![child];
    harness
        .state_mut()
        .edit_root("Lock parent", |project| {
            let at = project.timeline.find(group).unwrap();
            project.timeline.tracks[at.track].locked = true;
            Ok(())
        })
        .expect("ancestor lock must be committed");
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, &label)
            .accesskit_node()
            .is_disabled(),
        "the visible {operation:?} button must share the ancestor-lock guard"
    );
    let app = harness.state_mut();
    assert!(app.is_focused_scope_locked());
    let at = app.project().timeline.find(child).unwrap();
    assert!(
        !app.project().timeline.tracks[at.track].locked,
        "the selected local track is unlocked"
    );
    app.root_project().timeline.validate().unwrap();
    for (save, asset_kind) in [
        (LibraryCommand::SaveComposition, AssetKind::Composition),
        (LibraryCommand::SaveEffects, AssetKind::Effects),
        (LibraryCommand::SaveTemplate, AssetKind::Template),
    ] {
        assert!(
            Command::Context(ContextCommand::Library(save)).enabled(app),
            "reading a locked scope remains available: {save:?}"
        );
        selection::capture(app.project(), &app.state.selection, asset_kind)
            .expect("read-only capture remains valid");
    }
    let project = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    assert!(
        !command.enabled(app),
        "mutating library command must honor the locked ancestor: {operation:?}"
    );
    command.execute(app, &ctx);
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert!(
        app.state.notice.is_none(),
        "disabled dispatch must not attempt a rejected edit"
    );
    assert!(library.load(&entry.id).is_ok(), "source asset is untouched");
}

#[test]
fn composition_insertion_is_disabled_inside_locked_ancestor() {
    locked_scope_rejects(AssetKind::Composition, LibraryCommand::Insert);
}

#[test]
fn applying_effects_is_disabled_inside_locked_ancestor() {
    locked_scope_rejects(AssetKind::Effects, LibraryCommand::ApplyEffects);
}

#[test]
fn mixed_locked_effect_targets_are_rejected_atomically_without_an_error() {
    let directory = tempfile::tempdir().unwrap();
    let library = AssetLibrary::new(directory.path().join("library"));
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let first = app
        .add_annotation(Annotation::text("Unlocked target"), Some(0), Time::ZERO)
        .unwrap();
    let second = app
        .add_annotation(Annotation::text("Second target"), Some(1), Time::ZERO)
        .unwrap();
    let mut asset = selection::capture(app.project(), &[first], AssetKind::Effects).unwrap();
    asset.timeline.tracks[0].clips[0].effects.shadow = Some(Default::default());
    let entry = library
        .save("Atomic effects", AssetKind::Effects, &asset)
        .unwrap();
    app.state.selection = vec![first, second];
    app.state.library.root = Some(library.root().to_owned());
    app.state.library.selected = Some(entry.id.clone());
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, app| ui::library::show(ui, app, &Palette::DARK), app);
    harness.run();
    let command = Command::Context(ContextCommand::Library(LibraryCommand::ApplyEffects));
    let before = harness.state().root_project().clone();
    let history = harness.state().doc.editor.undo_id();
    assert!(
        command.enabled(harness.state()),
        "all unlocked targets are eligible"
    );
    command.execute(harness.state_mut(), &ctx);
    for id in [first, second] {
        assert!(
            harness
                .state()
                .project()
                .timeline
                .clip(id)
                .unwrap()
                .effects
                .shadow
                .is_some()
        );
    }
    assert!(harness.state_mut().doc.editor.undo());
    assert_eq!(harness.state().root_project(), &before);
    assert_eq!(harness.state().doc.editor.undo_id(), history);
    harness
        .state_mut()
        .edit("Lock one target", |project| {
            let at = project.timeline.find(second).unwrap();
            project.timeline.tracks[at.track].locked = true;
            Ok(())
        })
        .expect("valid local track lock");
    harness.run();
    let app = harness.state_mut();
    assert!(
        !app.is_focused_scope_locked(),
        "this is a local mixed-selection case"
    );
    let locked = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    assert!(
        !command.enabled(app),
        "one locked target must disable an atomic multi-target effect application"
    );
    command.execute(app, &ctx);
    assert_eq!(app.root_project(), &locked);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert!(
        app.state.notice.is_none(),
        "disabled command must not try a rejected edit"
    );
    // An explicit drop belongs to its own target, not to the unrelated selection.
    ui::library::apply_entry(app, &entry, None, Some(first));
    assert!(
        app.project()
            .timeline
            .clip(first)
            .unwrap()
            .effects
            .shadow
            .is_some()
    );
    assert!(
        app.project()
            .timeline
            .clip(second)
            .unwrap()
            .effects
            .shadow
            .is_none()
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &locked);
    assert_eq!(app.doc.editor.undo_id(), history);
    ui::library::apply_entry(app, &entry, None, Some(second));
    assert_eq!(app.root_project(), &locked);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert!(
        app.state.notice.is_none(),
        "a locked explicit drop target is rejected before editing"
    );
    assert!(
        harness
            .get_by_role_and_label(
                egui::accesskit::Role::Button,
                &LibraryCommand::ApplyEffects.label()
            )
            .accesskit_node()
            .is_disabled()
    );
    assert!(harness.state_mut().doc.editor.undo());
    assert!(
        command.enabled(harness.state()),
        "unlock restores eligibility for the whole selection"
    );
    harness
        .state_mut()
        .state
        .selection
        .push(ct_model::ClipId(u64::MAX));
    assert!(
        !command.enabled(harness.state()),
        "a stale target cannot be silently skipped either"
    );
}
