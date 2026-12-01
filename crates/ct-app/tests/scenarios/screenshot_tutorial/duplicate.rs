//! One generated keyboard Duplicate -> edit copy -> preview -> ordinary insertion.
use super::*;

fn milliseconds(h: &mut Harness<'static, Option<EditorApp>>, key: &str, value: f64) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_idle();
    let (target_node, target_tree) = h
        .get_by_role_and_label(Role::SpinButton, &label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(value)),
        },
    ));
    h.run_idle();
}
fn label(h: &mut Harness<'static, Option<EditorApp>>, value: &str) {
    click(h, Role::TextInput, "tutorial-label");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text(value.into()));
    h.key_press(Key::Enter);
    h.run_idle();
}
fn select(h: &mut Harness<'static, Option<EditorApp>>, index: usize, at: Time) {
    let row = format!("{index} · {} · first.bmp", at.clock());
    h.get_by_label(&row).scroll_to_me();
    h.run_idle();
    h.get_by_label(&row).click();
    h.run_idle();
}

#[test]
fn screenshot_tutorial_duplicate_edits_only_copy_and_inserts_independent_objects_with_shared_media()
{
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let owned = crate::failure_artifacts::FailureArtifacts::new("ct-tutorial-duplicate-");
    let first = owned.path().join("first.bmp");
    let second = owned.path().join("second.bmp");
    let originals = [
        bmp(&first, [128, 72], [40, 60, 230]),
        bmp(&second, [72, 128], [220, 80, 40]),
    ];
    let modified =
        [&first, &second].map(|path| std::fs::metadata(path).unwrap().modified().unwrap());
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    h.run_idle();
    app(&mut h)
        .edit("Generated duplicate backdrop", |project| {
            project.settings.canvas = [160, 90];
            project.timeline.insert_clip(
                0,
                ct_model::Clip::new(
                    Time::ZERO,
                    Time::from_seconds(9.0),
                    ClipSource::Color([32, 32, 32, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            Ok(())
        })
        .unwrap();
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    let baseline = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let revision = app(&mut h).doc.editor.revision();
    let ctx = h.ctx.clone();
    open(&mut h);
    ct_app::screenshot_tutorial::submit_paths(
        app(&mut h),
        vec![first.clone(), second.clone()],
        &ctx,
    );
    run_until(&mut h, |app| !app.screenshot_tutorial.busy());
    milliseconds(&mut h, "tutorial-duration", 1000.0);
    label(&mut h, "Original step");
    click(&mut h, Role::CheckBox, "tutorial-focus");
    click(&mut h, Role::CheckBox, "tutorial-click");
    click(&mut h, Role::Button, "tutorial-dissolve");

    let duplicate = ct_i18n::tr("tutorial-duplicate-step");
    h.get_by_role_and_label(Role::Button, &duplicate)
        .scroll_to_me();
    h.run_idle();
    assert!(
        !h.get_by_role_and_label(Role::Button, &duplicate)
            .accesskit_node()
            .is_disabled()
    );
    // AccessKit grants focus only; the keyboard activates the real egui Button.
    h.get_by_role_and_label(Role::Button, &duplicate).focus();
    h.run_idle();
    h.key_press(Key::Enter);
    h.run_idle();
    assert_eq!(
        h.get_by_role_and_label(Role::SpinButton, &ct_i18n::tr("tutorial-preview-time"))
            .accesskit_node()
            .numeric_value(),
        Some(1000.0),
        "copy is selected and its preview starts immediately after the original",
    );
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, &ct_i18n::tr("tutorial-label"))
            .value()
            .as_deref(),
        Some("Original step"),
    );
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
    assert!(!app(&mut h).screenshot_tutorial.busy());
    milliseconds(&mut h, "tutorial-duration", 2000.0);
    label(&mut h, "Copy step");
    select(&mut h, 1, Time::ZERO);
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, &ct_i18n::tr("tutorial-label"))
            .value()
            .as_deref(),
        Some("Original step"),
    );
    assert_eq!(
        h.get_by_role_and_label(Role::SpinButton, &ct_i18n::tr("tutorial-duration"))
            .accesskit_node()
            .numeric_value(),
        Some(1000.0),
    );
    select(&mut h, 2, Time::from_seconds(1.0));
    let preview = ct_i18n::tr("tutorial-preview");
    h.get_by_role_and_label(Role::Image, &preview)
        .scroll_to_me();
    h.run_idle();
    let center = h
        .get_by_role_and_label(Role::Image, &preview)
        .rect()
        .center();
    let pixels = h.render().unwrap();
    assert_eq!(
        pixels.get_pixel(center.x as u32, center.y as u32).0,
        [230, 60, 40, 255]
    );
    assert_eq!(app(&mut h).root_project(), &baseline);
    click(&mut h, Role::Button, "tutorial-insert");
    assert!(!app(&mut h).screenshot_tutorial.is_open());
    let inserted = app(&mut h).root_project().clone();
    assert_eq!(inserted.media.len(), 2, "copy reuses one media reference");
    assert_eq!(inserted.timeline.tracks[0], baseline.timeline.tracks[0]);
    let tracks = &inserted.timeline.tracks[baseline.timeline.tracks.len()..];
    assert_eq!(tracks.len(), 4);
    let images = &tracks[0].clips;
    assert_eq!(images.len(), 3);
    for (clip, (start, duration)) in images.iter().zip([(1, 1), (2, 2), (4, 3)]) {
        assert_eq!(clip.start, Time::from_seconds(f64::from(start)));
        assert_eq!(clip.duration, Time::from_seconds(f64::from(duration)));
    }
    assert_ne!(images[0].id, images[1].id);
    assert_eq!(images[0].source, images[1].source);
    assert_ne!(images[1].source, images[2].source);
    assert_eq!(
        tracks[0].transition_between(0).unwrap().duration,
        Time::from_millis(300)
    );
    assert_eq!(
        tracks[0].transition_between(1).unwrap().duration,
        Time::from_millis(300)
    );
    assert_eq!(tracks[1].clips.len(), 2);
    assert_ne!(tracks[1].clips[0].id, tracks[1].clips[1].id);
    assert_eq!(tracks[1].clips[0].source, tracks[1].clips[1].source);
    assert_eq!(tracks[2].clips.len(), 2);
    assert_eq!(tracks[2].clips[0].start, Time::from_millis(1500));
    assert_eq!(tracks[2].clips[1].start, Time::from_millis(2500));
    assert_eq!(tracks[3].clips.len(), 2);
    for (clip, text) in tracks[3].clips.iter().zip(["Original step", "Copy step"]) {
        let ClipSource::Annotation(annotation) = &clip.source else {
            panic!("ordinary editable label")
        };
        assert_eq!(annotation.text.as_ref().unwrap().text, text);
    }
    let frame =
        ct_engine::export::render_frame(&inserted, Time::from_millis(2100), [160, 90], None)
            .unwrap();
    let center = (45 * 160 + 80) * 4;
    assert_eq!(&frame[center..center + 4], &[230, 60, 40, 255]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &inserted);
    let saved = owned.path().join("duplicated.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    assert_eq!(ct_model::Project::load(&saved).unwrap(), inserted);
    let package = owned.path().join("duplicated.ctpack");
    let cancel = AtomicBool::new(false);
    ct_app::project_package::pack(&inserted, &package, &cancel, |_| {}).unwrap();
    let relocated =
        ct_app::project_package::unpack(&package, &owned.path().join("relocated"), &cancel, |_| {})
            .unwrap();
    let reopened = ct_model::Project::load(&relocated).unwrap();
    assert_eq!(reopened.timeline, inserted.timeline);
    assert_eq!(reopened.media.len(), 2);
    for (index, path) in [first, second].iter().enumerate() {
        assert_eq!(std::fs::read(path).unwrap(), originals[index]);
        assert_eq!(
            std::fs::metadata(path).unwrap().modified().unwrap(),
            modified[index]
        );
    }
    drop(h);
    owned.close().unwrap();
}
