//! Real preset dropdown selection and custom dimensions, without a playback device.
use super::*;
use ct_app::project_format::{self, CanvasPreset};
use ct_i18n::tr;
use egui::accesskit::Role;

fn settle(h: &mut Harness<'static, Option<EditorApp>>) {
    h.run_steps(2);
    h.run_idle();
}

pub fn flow() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        let before = app(&mut h).root_project().clone();
        let history = app(&mut h).doc.editor.undo_id();
        project_format::open(app(&mut h));
        h.run_idle();
        h.get_by_role_and_label(Role::ComboBox, &tr("project-format-preset"))
            .click();
        h.run_idle();
        // Reach the last row, then return to the requested monitor format. The
        // twenty-entry menu must remain operable within its bounded viewport.
        h.get_by_label(&tr("project-format-classic-2160"))
            .scroll_to_me();
        settle(&mut h);
        h.get_by_label(&tr("project-format-ultrawide-1440"))
            .scroll_to_me();
        settle(&mut h);
        h.get_by_label(&tr("project-format-ultrawide-1440")).click();
        h.run_idle();
        assert_eq!(
            app(&mut h).state.project_format.draft.unwrap().canvas,
            [3440, 1440]
        );
        assert_eq!(
            app(&mut h).root_project(),
            &before,
            "preset only changes the draft"
        );
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        screenshot(
            &mut h,
            &format!("phase13-project-format-ultrawide-{suffix}"),
        );
        h.get_by_label(&tr("project-format-apply")).click();
        h.run_idle();
        let changed = app(&mut h).root_project().clone();
        assert_eq!(changed.settings.canvas, [3440, 1440]);
        assert_eq!(changed.settings.frame_rate, before.settings.frame_rate);
        assert_eq!(changed.timeline, before.timeline);
        assert_eq!(changed.required_version(), before.required_version());
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before, "one Apply, one Undo");
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        app(&mut h).state.run(Action::Redo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &changed);

        project_format::open(app(&mut h));
        h.run_idle();
        let width = h
            .get_by_role_and_label(Role::SpinButton, &tr("project-format-width"))
            .rect()
            .center();
        drag_between(&mut h, width, width + egui::vec2(17.0, 0.0));
        h.run_idle();
        let custom = app(&mut h).state.project_format.draft.unwrap().canvas;
        assert!(
            custom[0] > 3440 && custom[0] < 3840,
            "custom width {custom:?}"
        );
        assert_eq!(custom[1], 1440);
        assert_eq!(CanvasPreset::for_canvas(custom), None);
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, &tr("project-format-preset"))
                .value(),
            Some(tr("project-format-custom"))
        );
        screenshot(&mut h, &format!("phase13-project-format-custom-{suffix}"));
        assert_eq!(
            app(&mut h).root_project(),
            &changed,
            "custom draft is not an edit"
        );
        h.get_by_label(&tr("project-format-cancel")).click();
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &changed);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
}
