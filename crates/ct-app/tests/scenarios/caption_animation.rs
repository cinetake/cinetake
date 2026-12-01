//! Actual preset choices, one-step Undo, preview phases and core-language layout.
use super::*;
use ct_i18n::tr;
use ct_model::{Project, Time};

fn choose(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let name = tr("cap-animation");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, &name)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, &name)
        .click();
    h.run_idle();
    h.get_by_label(&tr(key)).click();
    h.run_idle();
}

fn history(h: &mut Harness<'static, Option<EditorApp>>, action: Action, expected: &Project) {
    app(h).state.run(action);
    h.run_idle();
    assert_eq!(
        app(h).project(),
        expected,
        "one preset choice is one history step"
    );
}

fn preview_brightness(h: &mut Harness<'static, Option<EditorApp>>, millis: i64) -> u64 {
    app(h).state.playhead = Time::from_millis(millis);
    h.run_idle();
    let rect = app(h).state.canvas.last_view.shrink(8.0);
    let image = h.render().expect("generated caption preview");
    let x0 = rect.left().ceil().max(0.0) as u32;
    let x1 = (rect.right().floor().max(0.0) as u32).min(image.width());
    let y0 = rect.top().ceil().max(0.0) as u32;
    let y1 = (rect.bottom().floor().max(0.0) as u32).min(image.height());
    assert!(x1 > x0 + 100 && y1 > y0 + 100, "visible preview region");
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

fn overlap(
    h: &mut Harness<'static, Option<EditorApp>>,
    id: ct_model::captions::CaptionId,
    suffix: &str,
) {
    app(h)
        .edit("Generated overlapping caption phases", |p| {
            let original = p.timeline.captions.cue(id).unwrap().clone();
            let second = p.timeline.captions.add(
                Time::from_millis(1050),
                Time::from_millis(3050),
                original.text,
            );
            let cue = p.timeline.captions.cue_mut(second).unwrap();
            cue.style = original.style;
            cue.fade = original.fade;
            Ok(())
        })
        .unwrap();
    let at = Time::from_millis(1150);
    app(h).state.playhead = at;
    h.run_idle();
    let mut cache = ct_engine::annotations::AnnotationCache::new();
    let layers = ct_engine::captions::layers(app(h).project(), at, 1.0, &mut cache);
    assert_eq!(
        layers.len(),
        2,
        "both overlapping cue portions stay visible"
    );
    assert_ne!(
        layers[0].transform, layers[1].transform,
        "separate stack positions"
    );
    for (layer, expected) in layers.iter().zip([0.75, 0.5]) {
        assert!(layer.opacity > 0.0 && layer.opacity < 1.0);
        assert!((layer.opacity - expected).abs() < 1e-6);
    }
    screenshot(h, &format!("phase13-caption-fade-overlap-{suffix}"));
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
            .edit("Generated caption preset fixture", |p| {
                p.settings.canvas = [640, 360];
                p.settings.background = [12, 18, 24, 255];
                let id = p.timeline.captions.add(
                    Time::from_millis(1000),
                    Time::from_millis(3000),
                    "Caption phase".into(),
                );
                let cue = p.timeline.captions.cue_mut(id).unwrap();
                cue.style.background = Some([64, 192, 96, 160]);
                cue.style.text.size = 36.0;
                cue.style.margin = 24.0;
                Ok(id)
            })
            .unwrap();
        let a = app(&mut h);
        a.state.active_tool = ct_app::ui::tools::Tool::Captions;
        a.settings.show_tools = true;
        a.state.timeline.captions.selected = Some(id);
        a.state.playhead = Time::from_millis(1100);
        h.run_idle();
        let plain = app(&mut h).project().clone();
        assert_eq!(plain.required_version(), 3);
        assert!(
            h.query_by_label(&tr("cap-animation-static-output"))
                .is_none()
        );
        choose(&mut h, "cap-animation-fade");
        let animated = app(&mut h).project().clone();
        let cue = animated.timeline.captions.cue(id).unwrap();
        let fade = cue
            .fade
            .as_ref()
            .expect("actual Fade selection writes the cue");
        assert_eq!(animated.required_version(), 13);
        let mut without_fade = animated.clone();
        without_fade.timeline.captions.cue_mut(id).unwrap().fade = None;
        assert_eq!(
            without_fade, plain,
            "text, timing and style remain unchanged"
        );
        for (local, expected) in [(0, 0.0), (100, 0.5), (500, 1.0), (1900, 0.5)] {
            assert!((fade.opacity_at(Time::from_millis(local)) - expected).abs() < 1e-6);
        }
        h.get_by_label(&tr("cap-animation-static-output"));
        history(&mut h, Action::Undo, &plain);
        history(&mut h, Action::Redo, &animated);
        choose(&mut h, "cap-animation-fade");
        history(&mut h, Action::Undo, &plain); // Selecting the current preset adds no step.
        history(&mut h, Action::Redo, &animated);
        choose(&mut h, "cap-animation-none");
        assert_eq!(app(&mut h).project(), &plain);
        assert_eq!(app(&mut h).project().required_version(), 3);
        assert!(
            h.query_by_label(&tr("cap-animation-static-output"))
                .is_none()
        );
        history(&mut h, Action::Undo, &animated);
        history(&mut h, Action::Redo, &plain);
        choose(&mut h, "cap-animation-fade");
        let zero = preview_brightness(&mut h, 1000);
        let half = preview_brightness(&mut h, 1100);
        let full = preview_brightness(&mut h, 1500);
        assert!(
            zero < half && half < full,
            "preview phases {suffix}: zero={zero}, half={half}, full={full}"
        );
        app(&mut h).state.playhead = Time::from_millis(1100);
        h.run_idle();
        h.get_by_role_and_label(egui::accesskit::Role::ComboBox, &tr("cap-animation"))
            .scroll_to_me();
        h.run_idle();
        screenshot(&mut h, &format!("phase13-caption-fade-{suffix}"));
        overlap(&mut h, id, suffix);
    }
}
