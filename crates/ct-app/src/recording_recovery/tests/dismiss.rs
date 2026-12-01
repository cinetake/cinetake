use super::*;
use egui_kittest::{Harness, kittest::Queryable};

fn offers(registry: &Registry, ctx: &egui::Context) -> State {
    let mut state = State::new(registry.clone());
    state.discover(ctx);
    assert!(wait(&mut state).is_none());
    state
}

#[test]
fn failed_recovery_can_be_dismissed_and_does_not_reappear_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let registry = Registry::new(dir.path().join("registry"));
    let session = registry.begin(&dir.path().join("broken.mkv")).unwrap();
    let id = session.id().to_owned();
    let path = session.paths().media.clone();
    std::fs::write(&path, b"broken media").unwrap();
    drop(session);
    let ctx = egui::Context::default();
    let mut state = offers(&registry, &ctx);
    state.recover(&ctx, &id);
    assert!(wait(&mut state).is_none());
    assert!(state.error.is_some());

    state.dismiss(&ctx, vec![id]);
    assert!(wait(&mut state).is_none());
    assert!(!state.is_open());
    assert!(state.error.is_none());
    assert!(!offers(&registry, &ctx).is_open());
    assert_eq!(std::fs::read(path).unwrap(), b"broken media");
}

#[test]
fn stale_offer_respects_durable_dismissal_before_reading_damaged_metadata() {
    for file in ["session.json", "journal.jsonl"] {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::new(dir.path().join("registry"));
        let output = dir.path().join("recorded.mkv");
        let session = registry.begin(&output).unwrap();
        let id = session.id().to_owned();
        let media = session.paths().media.clone();
        std::fs::write(&media, b"owned original").unwrap();
        drop(session);

        let ctx = egui::Context::default();
        let mut stale = offers(&registry, &ctx);
        assert_eq!(stale.candidates[0].state, RecoveryState::Interrupted);
        let damaged = registry.root().join(&id).join(file);
        std::fs::write(&damaged, b"invalid metadata").unwrap();

        stale.recover(&ctx, &id);
        assert!(wait(&mut stale).is_none());
        assert!(stale.is_open());
        assert_eq!(stale.candidates.len(), 1);
        assert!(matches!(stale.error, Some((WorkKind::Recover, _))));

        let sibling = Registry::new(registry.root().to_owned());
        sibling.dismiss(&id).unwrap();
        assert!(sibling.discover().unwrap().is_empty());
        assert!(
            sibling.claim(&id).is_err(),
            "explicit custody still validates metadata"
        );

        stale.recover(&ctx, &id);
        assert!(wait(&mut stale).is_none());
        assert!(!stale.is_open());
        assert!(stale.candidates.is_empty());
        assert!(stale.error.is_none());
        assert_eq!(std::fs::read(&media).unwrap(), b"owned original");
        assert_eq!(std::fs::read(&damaged).unwrap(), b"invalid metadata");
        assert!(!output.exists());
    }
}

#[test]
fn dismiss_all_keeps_failed_entries_visible_and_can_be_retried() {
    let dir = tempfile::tempdir().unwrap();
    let registry = Registry::new(dir.path().join("registry"));
    let first = registry.begin(&dir.path().join("first.mkv")).unwrap();
    let first_id = first.id().to_owned();
    drop(first);
    let second = registry.begin(&dir.path().join("second.mkv")).unwrap();
    let second_id = second.id().to_owned();
    drop(second);
    let ctx = egui::Context::default();
    let mut state = offers(&registry, &ctx);
    let active = registry.claim(&second_id).unwrap();
    state.dismiss(&ctx, vec![first_id, second_id.clone()]);
    assert!(wait(&mut state).is_none());
    assert!(state.is_open());
    assert!(matches!(state.error, Some((WorkKind::Dismiss, _))));
    assert_eq!(state.candidates.len(), 1);
    assert_eq!(state.candidates[0].id, second_id);
    drop(active);
    state.dismiss(&ctx, vec![second_id]);
    assert!(wait(&mut state).is_none());
    assert!(!state.is_open());
    assert!(registry.discover().unwrap().is_empty());
}

#[test]
fn dismissal_of_pending_import_preserves_published_files() {
    let dir = tempfile::tempdir().unwrap();
    let registry = Registry::new(dir.path().join("registry"));
    let session = recorded(&registry, &dir.path().join("recorded.mkv"));
    let paths = session.paths().clone();
    let published = session.finish().unwrap();
    let output = published.path.clone();
    let output_cursor = published.cursor_path.clone().unwrap();
    let original_media = std::fs::read(&output).unwrap();
    let original_cursor = std::fs::read(&output_cursor).unwrap();
    let id = session.id().to_owned();
    drop(published);
    drop(session);
    let ctx = egui::Context::default();
    let mut state = offers(&registry, &ctx);
    assert_eq!(state.candidates[0].state, RecoveryState::PendingImport);
    state.dismiss(&ctx, vec![id]);
    assert!(wait(&mut state).is_none());
    assert!(!offers(&registry, &ctx).is_open());
    assert_eq!(std::fs::read(output).unwrap(), original_media);
    assert_eq!(std::fs::read(paths.media).unwrap(), original_media);
    assert_eq!(std::fs::read(output_cursor).unwrap(), original_cursor);
    assert_eq!(std::fs::read(paths.cursor).unwrap(), original_cursor);
}

#[test]
fn cancellation_after_persisting_dismissal_does_not_leave_a_stale_offer() {
    let dir = tempfile::tempdir().unwrap();
    let registry = Registry::new(dir.path().join("registry"));
    let session = registry.begin(&dir.path().join("broken.mkv")).unwrap();
    let id = session.id().to_owned();
    drop(session);
    let ctx = egui::Context::default();
    let mut state = offers(&registry, &ctx);
    state.dismiss(&ctx, vec![id]);
    let until = Instant::now() + Duration::from_secs(10);
    while state.worker.as_ref().unwrap().receiver.is_empty() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    state.cancel();
    assert!(state.poll().is_none());
    assert!(!state.is_open());
    assert!(state.candidates.is_empty());
    assert!(registry.discover().unwrap().is_empty());
}

#[test]
fn dialog_buttons_dismiss_unavailable_offers_individually_and_together() {
    for all in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::new(dir.path().join("registry"));
        for name in ["first.mkv", "second.mkv"] {
            let session = registry.begin(&dir.path().join(name)).unwrap();
            let descriptor = registry.root().join(session.id()).join("session.json");
            drop(session);
            std::fs::write(descriptor, b"broken").unwrap();
        }
        let state = offers(&registry, &egui::Context::default());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(|ui, state: &mut State| state.show(ui.ctx(), true), state);
        harness.run();
        if all {
            harness
                .get_by_label(&ct_i18n::tr("recording-recovery-dismiss-all"))
                .click();
        } else {
            harness
                .get_all_by_label(&ct_i18n::tr("recording-recovery-dismiss"))
                .next()
                .unwrap()
                .click();
        }
        harness.run_steps(2);
        assert!(wait(harness.state_mut()).is_none());
        harness.run_steps(2);
        assert_eq!(registry.discover().unwrap().len(), usize::from(!all));
        assert_eq!(harness.state().is_open(), !all);
        if !all {
            harness
                .get_by_label(&ct_i18n::tr("recording-recovery-dismiss"))
                .click();
            harness.run_steps(2);
            assert!(wait(harness.state_mut()).is_none());
            assert!(!harness.state().is_open());
        }
        assert!(!offers(&registry, &harness.ctx).is_open());
    }
}
