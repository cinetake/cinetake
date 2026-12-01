use super::*;
use crate::{settings::Settings, test_failure_artifacts::FailureArtifacts};
use std::time::{Duration, Instant};
fn wait(access: &mut Access, app: &EditorApp, ctx: &Context) {
    let start = Instant::now();
    while access.busy() {
        access.poll(app, ctx);
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(2));
    }
}
#[test]
fn owned_lut_worker_cancel_stale_failed_utf8_and_replaced_owner_retain_join_pins_and_budget() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = FailureArtifacts::new("ct-g8-lut-worker-");
    let path = directory.path().join("valid.cube");
    let bad = directory.path().join("invalid.cube");
    std::fs::write(&path, "LUT_3D_SIZE 2\n".to_owned() + &"0 0 1\n".repeat(8)).unwrap();
    std::fs::write(&bad, [0xff, 0xfe]).unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut access = Access::default();
    access.choose(&app, path.clone()).unwrap();
    access.hold = Some(Arc::new(AtomicBool::new(false)));
    access.approve(&app, 7).unwrap();
    assert!(access.busy());
    assert!(access.grant.is_none());
    assert_eq!(access.view().unwrap().state, LutInputState::Preparing);
    access.cancel();
    assert!(
        access.busy(),
        "cancellation retains the real Join until retirement"
    );
    wait(&mut access, &app, &ctx);
    assert!(access.grant.is_none());
    assert_eq!(access.resources(), 1);
    assert!(std::fs::OpenOptions::new().write(true).open(&path).is_err());
    access.choose(&app, path.clone()).unwrap();
    access.hold = Some(Arc::new(AtomicBool::new(false)));
    access.approve(&app, 8).unwrap();
    app.doc
        .editor
        .apply_root_untracked(|project| project.settings.background = [1, 2, 3, 255]);
    wait(&mut access, &app, &ctx);
    assert!(access.grant.is_none());
    assert_eq!(access.resources(), 2);
    access.choose(&app, bad.clone()).unwrap();
    access.approve(&app, 9).unwrap();
    wait(&mut access, &app, &ctx);
    assert_eq!(access.view().unwrap().state, LutInputState::Failed);
    assert!(access.grant.is_none());
    assert_eq!(access.resources(), 3);
    assert!(
        std::fs::remove_file(&bad).is_err(),
        "failed registered input keeps pin custody"
    );
    access.choose(&app, path).unwrap();
    access.approve(&app, 10).unwrap();
    wait(&mut access, &app, &ctx);
    assert_eq!(access.grant.as_ref().unwrap().id, 10);
    assert_eq!(access.grant.as_ref().unwrap()._parsed.size, 2);
    app.doc.editor = app.doc.editor.clone();
    access.poll(&app, &ctx);
    assert!(
        access.grant.is_none(),
        "same numeric document in another editor owner is not authority"
    );
    assert_eq!(access.resources(), 4);
    access.cancel();
    assert!(!access.busy());
}
