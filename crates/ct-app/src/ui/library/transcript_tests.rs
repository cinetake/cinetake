use super::*;

#[test]
fn new_from_legacy_template_strips_private_transcripts_without_rewriting_asset() {
    let directory = tempfile::tempdir().unwrap();
    let library = AssetLibrary::new(directory.path().to_owned());
    let (legacy, _) = crate::asset_library::transcript_tests::project(1);
    let entry = library
        .save("Owned template", AssetKind::Template, &legacy)
        .unwrap();
    let asset_path = directory
        .path()
        .join(&entry.id)
        .join(format!("project.{}", ct_brand::PROJECT_EXT));
    // Model an already-existing asset with private metadata, bypassing today's save guard.
    let original_bytes = legacy.to_json(None).unwrap().into_bytes();
    std::fs::write(&asset_path, &original_bytes).unwrap();
    assert_eq!(library.load(&entry.id).unwrap(), legacy);

    let context = egui::Context::default();
    let mut app = EditorApp::new(&context, crate::app::tests::settings(), None, None);
    let (recipient, _) = crate::asset_library::transcript_tests::project(2);
    app.edit("Owned recipient", |project| {
        *project = recipient.clone();
        Ok(())
    })
    .unwrap();
    app.state.library.root = Some(directory.path().to_owned());
    app.state.library.selected = Some(entry.id.clone());
    app.state.library.scan = Some(library.scan().unwrap());
    assert!(LibraryCommand::NewFromTemplate.enabled(&app));
    LibraryCommand::NewFromTemplate.execute(&mut app, &context);

    // The unsaved-document prompt must retain the old project's private state.
    assert_eq!(app.root_project(), &recipient);
    let pending = app
        .state
        .pending
        .take()
        .expect("template replacement awaits confirmation");
    let crate::app::Pending::FromTemplate(copy) = &pending else {
        panic!("expected a template replacement");
    };
    let mut expected = legacy.clone();
    expected.transcripts = Default::default();
    assert_eq!(copy.as_ref(), &expected);
    app.perform(pending);
    assert_eq!(app.root_project(), &expected);
    assert_eq!(std::fs::read(&asset_path).unwrap(), original_bytes);
    assert_eq!(library.load(&entry.id).unwrap(), legacy);
}
