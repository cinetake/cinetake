//! Session profile ownership; all speech workers are injected, with no model acquisition.
use super::*;
use backend::ModelProfile::{LargeV3TurboQ8, SmallQ8};

#[test]
fn same_profile_preserves_running_owner_and_reviewed_draft() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let before = history(&app);
    let owner = Arc::clone(&app.transcription_review.model_owner);
    let runtime = Arc::clone(app.transcription_review.runtime.as_ref().unwrap());
    assert_eq!(app.transcription_review.profile(), SmallQ8);
    let held = begin(&mut app, &ctx);
    assert!(!set_profile(&mut app, SmallQ8));
    assert!(!held.cancelled.load(Ordering::SeqCst));
    assert!(Arc::ptr_eq(&owner, &app.transcription_review.model_owner));
    assert!(Arc::ptr_eq(
        &runtime,
        app.transcription_review.runtime.as_ref().unwrap()
    ));
    ready(&mut app, &ctx, &held, cues());
    app.transcription_review.draft.as_mut().unwrap().rows[0]
        .cue
        .text = "Reviewed words".into();
    assert!(!set_profile(&mut app, SmallQ8));
    assert!(can_apply(&app));
    assert_eq!(
        app.transcription_review.draft.as_ref().unwrap().rows[0]
            .cue
            .text,
        "Reviewed words"
    );
    assert_eq!(history(&app), before);
}

#[test]
fn changed_profile_revokes_immediately_and_retires_before_the_next_request() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let before = history(&app);
    let settings = app.settings.clone();
    let owner = Arc::clone(&app.transcription_review.model_owner);
    let held = begin(&mut app, &ctx);
    app.transcription_review.open = false;
    assert!(set_profile(&mut app, LargeV3TurboQ8));
    assert!(!Arc::ptr_eq(&owner, &app.transcription_review.model_owner));
    assert!(held.cancelled.load(Ordering::SeqCst));
    assert!(!held.retired.load(Ordering::SeqCst));
    assert!(app.transcription_review.worker.is_some());
    assert!(app.transcription_review.active.is_none());
    assert!(app.transcription_review.draft.is_none());
    assert!(app.transcription_review.model.is_none());
    assert_eq!(app.transcription_review.vad.as_ref(), Some(&fixture.vad));
    assert!(app.transcription_review.runtime.is_none());
    assert!(!can_start(&app));
    // Existing-file admission is not hash verification; no real inference runs.
    assert!(configure(
        &mut app,
        fixture.model.clone(),
        fixture.vad.clone()
    ));
    assert_eq!(
        app.transcription_review.runtime.as_ref().unwrap().profile(),
        LargeV3TurboQ8
    );
    assert!(!start_with(&mut app, &ctx, |_, _| panic!(
        "unfinished owner must retire first"
    )));
    ready(&mut app, &ctx, &held, cues());
    assert!(held.retired.load(Ordering::SeqCst));
    assert!(
        app.transcription_review.draft.is_none(),
        "late old-profile report is never revived"
    );
    assert!(!can_apply(&app));
    assert!(can_start(&app));
    assert!(!start_with(&mut app, &ctx, |request, _| {
        assert!(held.retired.load(Ordering::SeqCst));
        assert_eq!(request.runtime.profile(), LargeV3TurboQ8);
        Err("injected request inspected without spawning".into())
    }));
    assert_eq!(history(&app), before);
    assert_eq!(app.settings, settings);
}

#[test]
fn returning_to_small_does_not_restore_an_old_ready_draft_or_model_choice() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let before = history(&app);
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    assert!(can_apply(&app));
    assert!(set_profile(&mut app, LargeV3TurboQ8));
    assert!(!can_apply(&app));
    assert!(set_profile(&mut app, SmallQ8));
    assert!(app.transcription_review.model.is_none());
    assert!(app.transcription_review.runtime.is_none());
    assert!(configure(
        &mut app,
        fixture.model.clone(),
        fixture.vad.clone()
    ));
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), before);
}

#[test]
fn actual_profile_control_binds_manual_setup_and_keeps_small_download_explicit() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use egui::accesskit::Role;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };
    let fixture = Fixture::new();
    let (_, mut app) = fixture.app();
    app.transcription_review.open = true;
    let before = history(&app);
    let settings = app.settings.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(520.0, 900.0))
        .build_ui_state(|ui, app: &mut EditorApp| show_window(app, ui.ctx()), app);
    h.run_steps(3);
    h.get_by_role_and_label(Role::ComboBox, &ct_i18n::tr("cap-generate-profile"))
        .click();
    h.run_steps(2);
    h.get_by_label(&ct_i18n::tr("cap-generate-profile-turbo"))
        .click();
    h.run_steps(3);
    assert_eq!(h.state().transcription_review.profile(), LargeV3TurboQ8);
    assert!(h.state().transcription_review.runtime.is_none());
    let download_label = ct_i18n::tr("cap-model-download-open");
    let download = h.get_by_role_and_label(Role::Button, &download_label);
    assert!(download.accesskit_node().is_disabled());
    assert!(
        !h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate-choose-model"))
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        !h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate-choose-vad"))
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(history(h.state()), before);
    assert_eq!(h.state().settings, settings);
}
