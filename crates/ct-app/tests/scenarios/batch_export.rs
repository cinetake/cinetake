use super::*;

pub fn flow() {
    use ct_app::batch_export::Outcome;
    use ct_app::export_presets::AudioCodec;
    use ct_app::ui::batch_export;
    use ct_model::{Clip, ClipSource, Project, Time};
    let root = tempfile::tempdir().unwrap();
    let mut sources = Vec::new();
    for name in ["One", "Two", "Three"] {
        let mut project = Project::default();
        project.settings.canvas = [160, 90];
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(0.2),
                    ClipSource::Color([100, 0, 0, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let path = root.path().join(format!("{name}.ctproj"));
        project.save(&path).unwrap();
        sources.push(path);
    }
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let original = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    batch_export::open(app(&mut h));
    let state = app(&mut h).state.batch_export.as_mut().unwrap();
    state.output_directory = root.path().to_owned();
    state.add_projects(sources.clone());
    // Rows and the shared settings change the centered modal's measured bounds.
    settle(&mut h);
    h.get_all_by_label("Move down").next().unwrap().click();
    settle(&mut h);
    assert_eq!(
        app(&mut h).state.batch_export.as_ref().unwrap().rows[0]
            .item
            .project,
        sources[1]
    );
    h.get_all_by_label("Remove").nth(2).unwrap().click();
    settle(&mut h);
    assert_eq!(
        app(&mut h).state.batch_export.as_ref().unwrap().rows.len(),
        2
    );
    let ctx = h.ctx.clone();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        screenshot(&mut h, &format!("phase10c-batch-{suffix}"));
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_steps(3);
    h.run_idle();
    for name in ["Two.ctproj", "One.ctproj"] {
        h.get_by_role_and_label(egui::accesskit::Role::Button, name)
            .click();
        settle(&mut h);
        for (field, value) in [
            ("Preset", "Custom"),
            ("Container", "WAV"),
            ("Video codec", "None"),
            ("Audio codec", "PCM"),
        ] {
            h.get_by_role_and_label(egui::accesskit::Role::ComboBox, field)
                .scroll_to_me();
            settle(&mut h);
            h.get_by_role_and_label(egui::accesskit::Role::ComboBox, field)
                .click();
            settle(&mut h);
            h.get_by_role_and_label(egui::accesskit::Role::Button, value)
                .scroll_to_me();
            settle(&mut h);
            h.get_by_role_and_label(egui::accesskit::Role::Button, value)
                .click();
            settle(&mut h);
            let state = app(&mut h).state.batch_export.as_ref().unwrap();
            assert_eq!(
                state.rows[state.selected.unwrap()].item.options.format,
                ct_app::export_presets::Format::Custom
            );
        }
    }
    for row in &app(&mut h).state.batch_export.as_ref().unwrap().rows {
        let encoding = row.item.options.encoding();
        assert_eq!(encoding.container, ct_media::Container::Wav);
        assert_eq!(encoding.video, None);
        assert_eq!(encoding.audio, Some(AudioCodec::Pcm));
        assert_eq!(row.item.output.extension().unwrap(), "wav");
    }
    h.run_idle();
    h.get_by_label("Start queue").click();
    run_until(&mut h, |app| {
        app.state
            .batch_export
            .as_ref()
            .is_some_and(|state| !state.is_running())
    });
    assert!(
        app(&mut h)
            .state
            .batch_export
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .all(|row| row.outcome == Some(Outcome::Completed))
    );
    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    let outputs = app(&mut h)
        .state
        .batch_export
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|row| {
            let info = ct_media::probe(&row.item.output).unwrap();
            assert!(info.video.is_empty());
            assert_eq!(info.audio.len(), 1);
            assert_eq!(info.audio[0].codec, "pcm_s16le");
            assert!((info.duration.as_seconds() - 0.2).abs() < 0.03);
            (
                row.item.output.clone(),
                std::fs::read(&row.item.output).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    h.get_by_label("Edit queue").click();
    h.run_idle();
    h.get_by_label("Start queue").click();
    run_until(&mut h, |app| {
        app.state
            .batch_export
            .as_ref()
            .is_some_and(|state| !state.is_running())
    });
    assert!(
        app(&mut h)
            .state
            .batch_export
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .all(|row| matches!(row.outcome, Some(Outcome::Failed(_))))
    );
    for (path, original_bytes) in outputs {
        assert_eq!(std::fs::read(path).unwrap(), original_bytes);
    }
    h.get_by_label("Edit queue").click();
    h.run_idle();
    let state = app(&mut h).state.batch_export.as_mut().unwrap();
    for (index, row) in state.rows.iter_mut().enumerate() {
        row.item.output = root.path().join(format!("cancel-{index}.wav"));
    }
    state.start(&ctx);
    state.cancel();
    run_until(&mut h, |app| {
        app.state
            .batch_export
            .as_ref()
            .is_some_and(|state| !state.is_running())
    });
    assert!(
        app(&mut h)
            .state
            .batch_export
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .all(|row| row.outcome == Some(Outcome::Cancelled))
    );
    h.get_by_label("Close").click();
    h.run_idle();
    assert!(app(&mut h).state.batch_export.is_none());
}

fn settle(h: &mut Harness<'static, Option<EditorApp>>) {
    h.run_steps(3);
    h.run_idle();
}

#[test]
fn queue_button_geometry_is_stable_when_the_pointer_enters() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    for size in [egui::vec2(1440.0, 900.0), egui::vec2(960.0, 600.0)] {
        let mut h = harness(Language::English, ThemeChoice::Dark);
        h.set_size(size);
        h.run_idle();
        ct_app::ui::batch_export::open(app(&mut h));
        app(&mut h)
            .state
            .batch_export
            .as_mut()
            .unwrap()
            .add_projects(
                ["One.ctproj", "Two.ctproj", "Three.ctproj"]
                    .map(Into::into)
                    .to_vec(),
            );
        settle(&mut h);
        let button = h.get_all_by_label("Move down").next().unwrap().rect();
        h.hover_at(button.center());
        h.step();
        assert_eq!(
            h.get_all_by_label("Move down").next().unwrap().rect(),
            button,
            "pointer movement must not resize the centered export modal"
        );
        assert!(h.ctx.content_rect().contains_rect(button));
        assert!(
            h.ctx
                .content_rect()
                .contains_rect(h.get_by_label("Start queue").rect())
        );
        h.get_all_by_label("Move down").next().unwrap().click();
        settle(&mut h);
        assert_eq!(
            app(&mut h).state.batch_export.as_ref().unwrap().rows[0]
                .item
                .project,
            std::path::PathBuf::from("Two.ctproj")
        );
    }
}

#[path = "batch_export/html_delivery.rs"]
mod html_delivery;

#[path = "batch_export/native_delivery.rs"]
mod native_delivery;
