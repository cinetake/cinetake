//! Explicit caption edge drafts, accessible controls, history and actual preview.
use super::*;
use ct_i18n::tr;
use ct_model::captions::CaptionFade;
use ct_model::{Project, Time};
use egui::accesskit::Role;

fn click(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let label = tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_idle();
}

fn set_ms(h: &mut Harness<'static, Option<EditorApp>>, key: &str, value: f64) {
    let label = tr(key);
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

fn history(h: &mut Harness<'static, Option<EditorApp>>, action: Action, expected: &Project) {
    app(h).state.run(action);
    h.run_idle();
    assert_eq!(app(h).project(), expected, "one Apply is one history step");
}

fn brightness(h: &mut Harness<'static, Option<EditorApp>>, millis: i64) -> u64 {
    app(h).state.playhead = Time::from_millis(millis);
    h.run_idle();
    let rect = app(h).state.canvas.last_view.shrink(8.0);
    let image = h.render().expect("generated caption preview");
    let x0 = rect.left().ceil().max(0.0) as u32;
    let x1 = (rect.right().floor().max(0.0) as u32).min(image.width());
    let y0 = rect.top().ceil().max(0.0) as u32;
    let y1 = (rect.bottom().floor().max(0.0) as u32).min(image.height());
    assert!(x1 > x0 + 100 && y1 > y0 + 100);
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .map(|(x, y)| {
            image.get_pixel(x, y).0[..3]
                .iter()
                .map(|&v| u64::from(v))
                .sum::<u64>()
        })
        .sum()
}

pub fn flow() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.run_idle();
        let id = app(&mut h)
            .edit("Generated caption duration fixture", |p| {
                p.settings.canvas = [640, 360];
                p.settings.background = [12, 18, 24, 255];
                let id = p.timeline.captions.add(
                    Time::from_millis(1000),
                    Time::from_millis(3000),
                    "Independent caption edges".into(),
                );
                let cue = p.timeline.captions.cue_mut(id).unwrap();
                cue.style.background = Some([64, 192, 96, 160]);
                cue.style.text.size = 36.0;
                cue.style.margin = 24.0;
                cue.fade = Some(CaptionFade::preset(Time::from_millis(2000)));
                Ok(id)
            })
            .unwrap();
        let a = app(&mut h);
        a.state.active_tool = ct_app::ui::tools::Tool::Captions;
        a.settings.show_tools = true;
        a.state.timeline.captions.selected = Some(id);
        a.state.playhead = Time::from_millis(1250);
        h.run_idle();
        let before = app(&mut h).project().clone();
        click(&mut h, "cap-fade-durations-edit");
        set_ms(&mut h, "cap-fade-duration-entry", 500.0);
        set_ms(&mut h, "cap-fade-duration-exit", 100.0);
        assert_eq!(
            app(&mut h).project(),
            &before,
            "draft does not edit the model"
        );
        click(&mut h, "cap-fade-durations-cancel");
        assert_eq!(app(&mut h).project(), &before);
        click(&mut h, "cap-fade-durations-edit");
        set_ms(&mut h, "cap-fade-duration-entry", 500.0);
        set_ms(&mut h, "cap-fade-duration-exit", 100.0);
        screenshot(&mut h, &format!("phase13-caption-durations-draft-{suffix}"));
        click(&mut h, "cap-fade-durations-apply");
        let after = app(&mut h).project().clone();
        let fade = after
            .timeline
            .captions
            .cue(id)
            .unwrap()
            .fade
            .as_ref()
            .unwrap();
        for (local, expected) in [(0, 0.0), (250, 0.5), (800, 1.0), (1950, 0.5)] {
            assert!((fade.opacity_at(Time::from_millis(local)) - expected).abs() < 1e-6);
        }
        let mut unchanged = after.clone();
        unchanged.timeline.captions.cue_mut(id).unwrap().fade =
            before.timeline.captions.cue(id).unwrap().fade.clone();
        assert_eq!(unchanged, before, "only the fade changes");
        history(&mut h, Action::Undo, &before);
        history(&mut h, Action::Redo, &after);
        click(&mut h, "cap-fade-durations-edit");
        click(&mut h, "cap-fade-durations-apply");
        history(&mut h, Action::Undo, &before);
        history(&mut h, Action::Redo, &after);
        let zero = brightness(&mut h, 1000);
        let half = brightness(&mut h, 1250);
        let full = brightness(&mut h, 1800);
        let exit = brightness(&mut h, 2950);
        assert!(
            zero < half && half < full && zero < exit && exit < full,
            "actual asymmetric preview {suffix}: {zero} {half} {full} {exit}"
        );
        app(&mut h)
            .edit("Generated edited caption curve", |p| {
                p.timeline
                    .captions
                    .cue_mut(id)
                    .unwrap()
                    .fade
                    .as_mut()
                    .unwrap()
                    .shift(Time::from_millis(-100));
                Ok(())
            })
            .unwrap();
        h.run_idle();
        let custom = app(&mut h).project().clone();
        click(&mut h, "cap-fade-durations-edit");
        h.get_by_label(&tr("cap-fade-durations-custom"));
        screenshot(
            &mut h,
            &format!("phase13-caption-durations-custom-{suffix}"),
        );
        h.run_idle();
        assert_eq!(
            app(&mut h).project(),
            &custom,
            "painting custom draft preserves edited phase"
        );
        click(&mut h, "cap-fade-durations-cancel");
        assert_eq!(app(&mut h).project(), &custom);
    }
}
