//! R1 root selector with synthetic displays only: no device opens or desktop pixels.
use super::*;
use ct_app::settings::{RecordingDefaults, RecordingSource};
use ct_app::ui::{recorder::RecorderDialog, recorder_webcam::WebcamSetup};
use ct_capture::win::MonitorInfo;

pub fn flow() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        scenario(language, suffix);
    }
}

fn scenario(language: Language, suffix: &str) {
    let mut h = harness(language, ThemeChoice::Dark);
    h.run_idle();
    let project = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let defaults = RecordingDefaults {
        source: RecordingSource::Region,
        region: [20, 30, 640, 360],
        microphone: false,
        system_audio: false,
        hardware: false,
        ..Default::default()
    };
    app(&mut h).state.recorder_dialog = Some(RecorderDialog::from_devices(
        &defaults,
        vec![
            MonitorInfo {
                index: 1,
                device: r"\\.\DISPLAY1".into(),
                name: "Synthetic left display".into(),
                origin: [-1600, 120],
                width: 1600,
                height: 900,
            },
            MonitorInfo {
                index: 3,
                device: r"\\.\DISPLAY3".into(),
                name: "Synthetic right display".into(),
                origin: [0, 0],
                width: 1600,
                height: 900,
            },
        ],
        Vec::new(),
        Vec::new(),
        WebcamSetup::from_devices(&defaults, Vec::new()),
    ));
    h.run_idle();
    // The existing monitor chooser remains the only way to change display mid-workflow.
    h.get_by_role_and_label(
        egui::accesskit::Role::ComboBox,
        &ct_i18n::tr("source-display"),
    )
    .click();
    h.run_idle();
    h.get_by_label("Synthetic right display – 1600 × 900")
        .click();
    h.run_idle();
    let mut previous = app(&mut h).state.recorder_dialog.as_ref().unwrap().region();
    for (index, ppp) in [1.0, 1.25, 1.5, 2.0].into_iter().enumerate() {
        h.get_by_role_and_label(
            egui::accesskit::Role::Button,
            &ct_i18n::tr("recorder-region-select"),
        )
        .click();
        h.step();
        h.set_pixels_per_point(ppp);
        h.step();
        h.set_size(egui::vec2(1600.0 / ppp, 900.0 / ppp));
        h.run_idle();
        assert_eq!(
            app(&mut h)
                .state
                .recorder_region
                .selection()
                .unwrap()
                .monitor()
                .id,
            r"\\.\DISPLAY3"
        );
        let x = 160.0 + index as f32 * 20.0;
        let start = egui::pos2(x / ppp, 520.0 / ppp);
        let end = egui::pos2(1280.0 / ppp, 840.0 / ppp);
        let (from, to) = if index % 2 == 0 {
            (start, end)
        } else {
            (end, start)
        };
        // On re-entry the previous region is active. Shift starts a fresh
        // rectangle even when the press would grab its edge or interior.
        if index > 0 {
            assert_eq!(
                app(&mut h)
                    .state
                    .recorder_region
                    .selection()
                    .unwrap()
                    .rect(),
                previous
            );
            h.event(egui::Event::ModifiersChanged(Modifiers::SHIFT));
        }
        drag(&mut h, from, to);
        h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        h.run_idle();
        let expected = [x as u32, 520, 1280 - x as u32, 320];
        assert_eq!(
            app(&mut h)
                .state
                .recorder_region
                .selection()
                .unwrap()
                .rect(),
            expected,
            "physical geometry at {ppp}"
        );
        // Grow from a corner, shrink from the opposite edge, then move.
        let point = |x, y| egui::pos2(x / ppp, y / ppp);
        drag(&mut h, end, point(1360.0, 880.0));
        assert_eq!(
            app(&mut h)
                .state
                .recorder_region
                .selection()
                .unwrap()
                .rect(),
            [x as u32, 520, 1360 - x as u32, 360]
        );
        drag(&mut h, point(x, 650.0), point(x + 40.0, 700.0));
        drag(&mut h, point(700.0, 650.0), point(720.0, 610.0));
        h.run_idle();
        let expected = [x as u32 + 60, 480, 1320 - x as u32, 360];
        assert_eq!(
            app(&mut h)
                .state
                .recorder_region
                .selection()
                .unwrap()
                .rect(),
            expected,
            "adjusted geometry at {ppp}"
        );
        assert_eq!(
            app(&mut h).state.recorder_dialog.as_ref().unwrap().region(),
            previous,
            "drag remains a draft"
        );
        let screen = h.ctx.viewport_rect();
        for key in ["recorder-region-use", "dialog-cancel"] {
            assert!(
                screen.contains_rect(
                    h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr(key))
                        .rect()
                ),
                "control at {ppp}"
            );
        }
        if index == 1 {
            screenshot(&mut h, &format!("block3-region-select-{suffix}"));
        }
        if index == 3 {
            screenshot(&mut h, &format!("block3-region-dpi-200-{suffix}"));
        }
        h.get_by_role_and_label(
            egui::accesskit::Role::Button,
            &ct_i18n::tr("recorder-region-use"),
        )
        .click();
        h.step();
        h.step();
        h.set_pixels_per_point(1.0);
        h.step();
        h.set_size(egui::vec2(1440.0, 900.0));
        h.run_idle();
        assert!(!app(&mut h).state.recorder_region.is_open());
        assert_eq!(
            app(&mut h).state.recorder_dialog.as_ref().unwrap().region(),
            expected
        );
        assert_eq!(app(&mut h).root_project(), &project);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert!(!app(&mut h).doc.is_dirty());
        previous = expected;
    }
    screenshot(&mut h, &format!("block3-region-setup-{suffix}"));
    // Escape and the visible Cancel button each preserve the already accepted draft.
    for escape in [true, false] {
        if escape {
            let ctx = h.ctx.clone();
            app(&mut h).set_theme(&ctx, ThemeChoice::Light);
            h.run_idle();
        }
        h.get_by_role_and_label(
            egui::accesskit::Role::Button,
            &ct_i18n::tr("recorder-region-select"),
        )
        .click();
        h.step();
        h.set_size(egui::vec2(1600.0, 900.0));
        h.run_idle();
        drag(&mut h, egui::pos2(400.0, 600.0), egui::pos2(900.0, 800.0));
        if escape {
            h.run_idle();
            screenshot(&mut h, &format!("block3-region-light-{suffix}"));
            h.key_press(Key::Escape);
        } else {
            h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("dialog-cancel"))
                .click();
        }
        h.step();
        h.step();
        h.set_size(egui::vec2(1440.0, 900.0));
        h.run_idle();
        assert!(!h.ctx.global_style().visuals.dark_mode);
        assert_eq!(
            app(&mut h).state.recorder_dialog.as_ref().unwrap().region(),
            previous
        );
    }
    h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("dialog-cancel"))
        .click();
    h.run_idle();
    assert!(app(&mut h).state.recorder_dialog.is_none());
    assert_eq!(app(&mut h).root_project(), &project);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
}

fn drag(h: &mut Harness<'static, Option<EditorApp>>, from: egui::Pos2, to: egui::Pos2) {
    h.hover_at(from);
    h.step();
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    for fraction in [0.25, 0.6, 1.0] {
        h.hover_at(from + (to - from) * fraction);
        h.step();
    }
    h.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
}
