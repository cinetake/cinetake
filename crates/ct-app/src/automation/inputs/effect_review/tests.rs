use super::*;
use crate::{settings::Settings, test_failure_artifacts::FailureArtifacts};
use std::time::{Duration, Instant};
const PACKAGE:&[u8]=br#"{"version":1,"profile":"clip-color-v1","name":"Package identity","author":"Generated author","license":"Declared CC0-1.0","expression":"rgb","parameters":[],"required_capabilities":["clip-color"]}"#;
fn wait(access: &mut Access, app: &EditorApp, ctx: &Context) {
    let start = Instant::now();
    while access.busy() {
        access.poll(app, ctx);
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}
#[test]
fn effect_preparation_review_approval_one_shot_owner_and_retirement_keep_history_and_registration_boundaries()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = FailureArtifacts::new("ct-g8-effect-access-");
    let path = directory.path().join("package.ctfx");
    std::fs::write(&path, PACKAGE).unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut access = Access::default();
    let original = app.root_project().clone();
    let h = history(&app);
    access.hold = Some(Arc::new(AtomicBool::new(false)));
    access.choose(&app, path.clone()).unwrap();
    assert!(access.busy());
    assert_eq!(
        access.view().unwrap().state,
        ColorEffectInputState::Preparing
    );
    assert!(access.view().unwrap().name.is_none());
    assert_eq!(access.grant(), None);
    assert_eq!(access.resources(), 0);
    assert!(access.approve(&app, 1).is_err());
    access.cancel();
    assert!(
        access.busy(),
        "unregistered candidate retains actual Join until retirement"
    );
    assert!(std::fs::OpenOptions::new().write(true).open(&path).is_err());
    wait(&mut access, &app, &ctx);
    assert_eq!(access.resources(), 0);
    assert!(std::fs::OpenOptions::new().write(true).open(&path).is_ok());
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), h);
    access.choose(&app, path.clone()).unwrap();
    wait(&mut access, &app, &ctx);
    let view = access.view().unwrap();
    assert_eq!(view.state, ColorEffectInputState::Review);
    assert_eq!(view.name.as_deref(), Some("Package identity"));
    assert_eq!(view.author.as_deref(), Some("Generated author"));
    assert_eq!(view.license.as_deref(), Some("Declared CC0-1.0"));
    assert_eq!(view.grant, None);
    assert_eq!(access.grant(), None);
    assert_eq!(access.resources(), 0);
    access.cancel();
    assert!(std::fs::OpenOptions::new().write(true).open(&path).is_ok());
    access.choose(&app, path.clone()).unwrap();
    wait(&mut access, &app, &ctx);
    app.doc
        .editor
        .apply_root_untracked(|project| project.settings.background = [1, 2, 3, 255]);
    assert_eq!(
        access.approve(&app, 2).unwrap_err().code,
        Code::StaleDocument
    );
    assert_eq!(access.resources(), 0);
    assert_eq!(access.grant(), None);
    let before = app.root_project().clone();
    let h = history(&app);
    access.choose(&app, path.clone()).unwrap();
    wait(&mut access, &app, &ctx);
    access.approve(&app, 7).unwrap();
    assert_eq!(access.view().unwrap().state, ColorEffectInputState::Ready);
    assert_eq!(access.grant(), Some(7));
    let grant = access.current(&app, 7).unwrap();
    assert_eq!(grant.package.name, "Package identity");
    assert_eq!(grant.approved.resource_count(), 1);
    assert_eq!(access.resources(), 1);
    assert!(access.consume(9999).is_err());
    assert!(access.current(&app, 7).is_ok());
    access.consume(7).unwrap();
    assert_eq!(access.grant(), None);
    assert_eq!(access.current(&app, 7).err().unwrap().code, Code::NotFound);
    assert_eq!(access.resources(), 1);
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    assert!(
        std::fs::OpenOptions::new().write(true).open(&path).is_err(),
        "final approval and consumption retain registered pins"
    );
    access.choose(&app, path.clone()).unwrap();
    wait(&mut access, &app, &ctx);
    access.approve(&app, 8).unwrap();
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(
        access.current(&app, 8).err().unwrap().code,
        Code::StaleDocument
    );
    access.poll(&app, &ctx);
    assert_eq!(access.grant(), None);
    assert_eq!(access.resources(), 2);
    assert_eq!(std::fs::read(path).unwrap(), PACKAGE);
}
