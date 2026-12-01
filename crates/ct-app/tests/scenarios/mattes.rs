use super::*;

pub fn flow() {
    use ct_model::{Clip, ClipSource, Time, matte::MatteMode};
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .edit("Test matte", |p| {
            p.timeline.tracks[1].name = Some("Mask track".into());
            p.timeline.tracks[1].hidden = true;
            p.timeline.insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(5.0),
                    ClipSource::Color([128, 128, 128, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(5.0),
                    ClipSource::Color([240, 40, 40, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    app(&mut h).state.selection = vec![id];
    h.run_idle();
    h.get_by_label("Track / media matte").scroll_to_me();
    h.run_idle();
    h.get_by_label("Track / media matte").click();
    h.run_idle();
    h.get_by_label("Matte source").scroll_to_me();
    h.run_idle();
    h.get_by_label("Matte source").click();
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Mask track")
        .click();
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .matte
            .is_some()
    );
    for (mode, label) in [
        (MatteMode::Luma, "Luminance"),
        (MatteMode::LumaInverted, "Inverted luminance"),
        (MatteMode::AlphaInverted, "Inverted alpha"),
    ] {
        h.get_by_label("Matte mode").scroll_to_me();
        h.run_idle();
        h.get_by_label("Matte mode").click();
        h.run_idle();
        h.get_by_label(label).click();
        h.run_idle();
        assert_eq!(
            app(&mut h)
                .project()
                .timeline
                .clip(id)
                .unwrap()
                .effects
                .matte
                .unwrap()
                .mode,
            mode
        );
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .matte
            .unwrap()
            .mode,
        MatteMode::LumaInverted
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    app(&mut h).state.run(Action::Export);
    // The centered modal and each popup need measurement before coordinate clicks.
    settle(&mut h);
    for (field, value) in [("Preset", "Custom"), ("Container", "MKV")] {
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
        assert_eq!(
            app(&mut h)
                .state
                .export_dialog
                .as_ref()
                .unwrap()
                .options
                .format,
            ct_app::export_presets::Format::Custom
        );
    }
    assert_eq!(
        app(&mut h)
            .state
            .export_dialog
            .as_ref()
            .unwrap()
            .options
            .encoding()
            .container,
        ct_media::Container::Matroska
    );
    for mode in ct_engine::captions::CaptionExport::ALL {
        h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Caption export mode")
            .scroll_to_me();
        settle(&mut h);
        h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Caption export mode")
            .click();
        settle(&mut h);
        h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr(mode.label()))
            .scroll_to_me();
        settle(&mut h);
        h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr(mode.label()))
            .click();
        settle(&mut h);
        assert_eq!(
            app(&mut h)
                .state
                .export_dialog
                .as_ref()
                .unwrap()
                .options
                .captions,
            mode
        );
    }
    h.key_press(Key::Escape);
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase9-mattes-{suffix}"));
        app(&mut h).state.run(Action::Export);
        settle(&mut h);
        screenshot(&mut h, &format!("phase9-export-{suffix}"));
        h.key_press(Key::Escape);
        h.run_idle();
    }
}

fn settle(h: &mut Harness<'static, Option<EditorApp>>) {
    h.run_steps(3);
    h.run_idle();
}
