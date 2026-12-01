use super::*;

pub(super) fn generate_keyboard() {
    let input = Input::new(4, false);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let (mut h, id) = input.fresh(language);
        generate(&mut h);
        assert!(review::can_start(app(&mut h)));
        assert!(
            !h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate-start"))
                .accesskit_node()
                .is_disabled()
        );
        let before = Snapshot::take(&mut h);
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, &label()).value(),
            Some(option(1))
        );
        // AccessKit only grants keyboard focus; Enter activates the real egui
        // ComboBox and then the actual option. No model mutation or Click action.
        h.get_by_role_and_label(Role::ComboBox, &label()).focus();
        h.step();
        h.key_press(Key::Enter);
        h.run_steps(3);
        let second = option_label(&h, 2);
        h.get_by_role_and_label(Role::Button, &second).focus();
        h.step();
        h.key_press(Key::Enter);
        h.run_idle();
        let wanted = expected(&before.project, id, 2);
        before.changed(&mut h, &wanted);
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, &label()).value(),
            Some(option(2))
        );
        assert!(review::can_start(app(&mut h)));
        // A chooser is shared between surfaces: returning to Properties shows
        // the same saved binding, not a generation-only override.
        app(&mut h).settings.show_tools = false;
        app(&mut h).settings.show_properties = true;
        h.run_idle();
        let values: Vec<_> = h
            .get_all_by_role_and_label(Role::ComboBox, &label())
            .map(|node| node.value())
            .collect();
        assert_eq!(values, vec![Some(option(2)), Some(option(2))]);
        screenshot(&mut h, &format!("phase13-audio-choice-generate-{suffix}"));
        input.check();
        drop(h);
    }
}

fn missing(ctx: &egui::Context) -> Vec<char> {
    ctx.fonts_mut(|fonts| {
        TITLE
            .chars()
            .filter(|ch| !fonts.has_glyph(&FontId::proportional(14.0), *ch))
            .collect()
    })
}

fn host_fonts(language: Language) {
    let ctx = egui::Context::default();
    let mut fonts = ct_app::fonts::FontState::install(&ctx, language);
    fonts.ensure_cjk(&ctx, language);
    ctx.run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    assert!(
        missing(&ctx).is_empty(),
        "HOST FONT PREREQUISITE, not a chooser product RED"
    );
}

fn panel(h: &Ui) -> Rect {
    egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("properties"))
        .expect("actual Properties panel")
        .outer_rect
}

fn painted_title(h: &Ui, area: Rect) -> bool {
    fn contains(shape: &Shape, clip: Rect, area: Rect) -> bool {
        match shape {
            Shape::Text(text) => {
                text.galley.job.text.contains(TITLE)
                    && clip
                        .intersect(shape.visual_bounding_rect())
                        .intersect(area)
                        .is_positive()
            }
            Shape::Vec(shapes) => shapes.iter().any(|shape| contains(shape, clip, area)),
            _ => false,
        }
    }
    h.output()
        .shapes
        .iter()
        .any(|shape| contains(&shape.shape, shape.clip_rect, area))
}

pub(super) fn narrow_titles() {
    let input = Input::new(4, true);
    // Three separate fresh contexts: one language/scale pair each, not a full
    // Cartesian matrix or a claim about native Windows per-monitor DPI changes.
    for (language, suffix, ppp) in [
        (Language::English, "en", 1.0),
        (Language::German, "de", 1.5),
        (Language::Russian, "ru", 2.0),
    ] {
        host_fonts(language);
        let (mut h, id) = input.fresh(language);
        assert!(
            !missing(&h.ctx).is_empty(),
            "fresh context must not inherit the separate host control"
        );
        // A constant identity crop with Linear easing keeps the unrelated
        // localized Crop easing row compact. Parent-width checks below exercise
        // the actual chooser/splitter; later assertions compare the whole model.
        // This does not claim the default Properties panel is this narrow in
        // every language; its unwrapped easing row has an intrinsic minimum.
        app(&mut h)
            .edit("Generated constant linear crop fixture", |project| {
                let at = project.timeline.find(id).unwrap();
                let crop = &mut project.timeline.tracks[at.track].clips[at.index]
                    .transform
                    .crop;
                assert_eq!(crop.value, [0.0; 4]);
                assert!(crop.keyframes.is_empty());
                crop.set_at(Time::ZERO, [0.0; 4], true);
                crop.keyframes[0].easing = ct_model::Easing::Linear;
                assert_eq!(crop.at(Time::ZERO), [0.0; 4]);
                assert_eq!(crop.at(Time::from_millis(4000)), [0.0; 4]);
                Ok(())
            })
            .unwrap();
        h.set_pixels_per_point(ppp);
        h.step();
        h.set_size(egui::vec2(1440.0, 1200.0));
        app(&mut h).settings.show_properties = true;
        h.run_idle();
        h.step();
        h.run_idle();
        // Existing localized inspector rows exceed the original 270-point
        // fixture assumption. Observed EN/DE/RU parent floors are 245/279/323.7.
        // First widen with the actual splitter so every locale can truly shrink;
        // the 330-point fixture ceiling is not a universal panel minimum.
        let initial = panel(&h);
        let from = egui::pos2(initial.left() + 1.0, initial.center().y);
        drag_between(&mut h, from, from - egui::vec2(160.0, 0.0));
        h.run_idle();
        let wide = panel(&h);
        assert!(
            wide.width() > initial.width() + 100.0,
            "actual Properties splitter must first widen: {initial:?} -> {wide:?}"
        );
        let from = egui::pos2(wide.left() + 1.0, wide.center().y);
        let toward_minimum = egui::pos2(wide.right() - 240.0 + 1.0, from.y);
        drag_between(&mut h, from, toward_minimum);
        h.run_idle();
        let narrow = panel(&h);
        assert!(
            narrow.width() + 100.0 < wide.width() && narrow.width() <= 330.0,
            "actual Properties splitter must narrow: {wide:?} -> {narrow:?}"
        );
        let before = Snapshot::take(&mut h);
        let combo_label = label();
        let combo = h.get_by_role_and_label(Role::ComboBox, &combo_label);
        assert!(
            narrow.contains_rect(combo.rect()),
            "visible chooser stays inside narrow Properties"
        );
        let selected = combo.value().unwrap();
        assert!(
            selected.contains(TITLE) && selected.contains(&option(1)),
            "full current accessible value: {selected}"
        );
        assert!(
            painted_title(&h, narrow),
            "actual painted title must reach the narrow Properties panel"
        );
        assert!(
            missing(&h.ctx).is_empty(),
            "visible stream titles request existing host CJK glyphs"
        );
        open(&mut h);
        let first = option_label(&h, 1);
        let second = option_label(&h, 2);
        assert_ne!(
            first, second,
            "duplicate titles remain distinct global-index options"
        );
        assert!(first.contains(TITLE) && second.contains(TITLE));
        assert!(
            h.ctx
                .viewport_rect()
                .contains_rect(h.get_by_role_and_label(Role::Button, &second).rect())
        );
        h.get_by_role_and_label(Role::Button, &second).click();
        h.run_idle();
        before.changed(&mut h, &expected(&before.project, id, 2));
        assert!(
            h.get_by_role_and_label(Role::ComboBox, &label())
                .value()
                .unwrap()
                .contains(&option(2))
        );
        h.remove_cursor();
        h.run_idle();
        screenshot(&mut h, &format!("phase13-audio-choice-title-{suffix}"));
        input.check();
        drop(h);
    }
}
