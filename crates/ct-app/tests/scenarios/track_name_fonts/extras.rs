use super::*;

#[test]
fn hidden_name_requires_actual_vertical_reveal() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = fresh();
    const COUNT: usize = 16;
    app(&mut h)
        .edit("Generated overflowing tracks", |p| {
            for index in 1..COUNT {
                p.timeline.add_track(index);
            }
            Ok(())
        })
        .unwrap();
    settle(&mut h);
    // Top-most is the highest model index. The named track is at the bottom.
    assert!(h.query_by_label(ASCII).is_none());
    let y = app(&mut h)
        .state
        .timeline
        .screen_pos(Time::ZERO, 0, COUNT)
        .y;
    assert!(y > h.ctx.viewport_rect().bottom());
    app(&mut h)
        .edit("Name a hidden track", |p| {
            p.timeline.tracks[0].name = Some(CJK.into());
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let revision = app(&mut h).doc.editor.revision();
    settle(&mut h);
    assert!(h.query_by_label(CJK).is_none());
    assert!(!painted(&h, CJK, h.ctx.viewport_rect()));
    assert!(
        missing(&h.ctx),
        "offscreen track must not request system fonts"
    );

    let lane = app(&mut h)
        .state
        .timeline
        .screen_pos(Time::from_millis(200), COUNT - 1, COUNT);
    assert!(h.ctx.viewport_rect().contains(lane));
    h.hover_at(lane);
    h.step();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        phase: egui::TouchPhase::Move,
        delta: egui::vec2(0.0, -6000.0),
        modifiers: Modifiers::NONE,
    });
    h.run_steps(4);
    h.remove_cursor();
    settle(&mut h);
    assert!(app(&mut h).state.timeline.scroll_y > 0.0);
    let rect = h.get_by_label(CJK).rect();
    assert!(h.ctx.viewport_rect().contains_rect(rect));
    assert!(painted(&h, CJK, rect));
    assert!(
        !missing(&h.ctx),
        "revealed track name must request installed glyphs"
    );
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
}

// A truncated galley still contains the full source in job.text. Check what
// its laid-out rows actually contain before treating the tooltip as independent.
fn laid_out_names(h: &H, name: &str) -> Vec<(bool, String)> {
    fn visit(shape: &Shape, clip: Rect, name: &str, output: &mut Vec<(bool, String)>) {
        match shape {
            Shape::Vec(children) => {
                for child in children {
                    visit(child, clip, name, output);
                }
            }
            Shape::Text(t)
                if t.galley.job.text == name
                    && clip.intersect(shape.visual_bounding_rect()).is_positive() =>
            {
                let chars = t
                    .galley
                    .rows
                    .iter()
                    .flat_map(|r| r.glyphs.iter().map(|g| g.chr))
                    .collect();
                output.push((t.galley.elided, chars));
            }
            _ => {}
        }
    }
    let mut output = Vec::new();
    for s in &h.output().shapes {
        visit(
            &s.shape,
            s.clip_rect.intersect(h.ctx.viewport_rect()),
            name,
            &mut output,
        );
    }
    output
}

#[test]
fn only_open_full_track_name_tooltip_requests_elided_suffix() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = fresh();
    let name = format!("Wide ASCII prefix for track number seventeen {CJK}");
    app(&mut h)
        .edit("Generated ellipsized track name", |p| {
            p.timeline.tracks[0].name = Some(name.clone());
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let revision = app(&mut h).doc.editor.revision();
    settle(&mut h);
    let rect = h.get_by_label(&name).rect();
    let shown = laid_out_names(&h, &name);
    assert!(
        !shown.is_empty()
            && shown.iter().all(|(elided, text)| *elided
                && text.starts_with("Wide")
                && !text.chars().any(|ch| CJK.contains(ch))),
        "fixture: only an elided ASCII prefix is laid out at rest: {shown:?}"
    );
    assert!(
        missing(&h.ctx),
        "an ellipsized suffix alone must not request fonts before hover"
    );
    h.hover_at(rect.center());
    h.run_steps(6);
    let shown = laid_out_names(&h, &name);
    assert!(
        shown
            .iter()
            .any(|(elided, text)| !elided && text.ends_with(CJK)),
        "fixture: opened full-name tooltip must paint its suffix: {shown:?}"
    );
    assert!(
        !missing(&h.ctx),
        "opened track name tooltip must supply its own CJK glyphs"
    );
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
}

#[test]
fn localized_locked_child_name_first_typing_and_one_undo() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = fresh();
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        let group = app(&mut h)
            .edit("Generated nested tracks", |p| {
                let mut child = Timeline::with_tracks(1);
                child.tracks[0].name = Some("Locked child track".into());
                let duration = Time::from_millis(6000);
                child.insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        duration,
                        ClipSource::Color([12, 34, 56, 255]),
                        Time::ZERO,
                        None,
                    ),
                )?;
                child.tracks[0].locked = true;
                child.tracks[0].camera_exempt = true;
                child.tracks[0].set_display_height(98);
                assert_eq!(
                    p.timeline.tracks[0].id, child.tracks[0].id,
                    "fixture must reuse a local ID across owners"
                );
                p.timeline.insert_clip(
                    0,
                    Clip::new(
                        duration,
                        duration,
                        ClipSource::Group(Box::new(ct_model::Group::new(child))),
                        Time::ZERO,
                        Some(duration),
                    ),
                )
            })
            .unwrap();
        ct_app::ui::groups::open(app(&mut h), group);
        app(&mut h).state.focused_track = 0;
        h.run_idle();
        assert_eq!(app(&mut h).doc.editor.path(), &[group]);
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let revision = app(&mut h).doc.editor.revision();
        app(&mut h).state.run(Action::TrackSettings);
        h.run_steps(3);
        h.run_idle();
        let label = ct_i18n::tr("track-settings-name");
        let field = h.get_by_role_and_label(Role::TextInput, &label);
        assert_eq!(field.value().as_deref(), Some("Locked child track"));
        assert!(!field.accesskit_node().is_disabled());
        assert!(
            h.get_by_role_and_label(Role::CheckBox, &ct_i18n::tr("camera-follow"))
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            missing(&h.ctx),
            "independent first typing starts unprimed in {suffix}"
        );
        field.click();
        h.step();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text(CJK.into()));
        h.step();
        settle(&mut h);
        let field = h.get_by_role_and_label(Role::TextInput, &label);
        assert_eq!(field.value().as_deref(), Some(CJK));
        assert!(painted(&h, CJK, field.rect()));
        assert!(
            !missing(&h.ctx),
            "first typing in the locked child name draft needs installed glyphs"
        );
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert_eq!(app(&mut h).doc.editor.revision(), revision);
        assert_eq!(ct_i18n::language(), language);
        screenshot(&mut h, &format!("phase13-track-name-locked-draft-{suffix}"));

        h.key_press(Key::Enter);
        h.run_idle();
        assert!(app(&mut h).state.track_settings.is_none());
        assert_eq!(app(&mut h).doc.editor.path(), &[group]);
        let mut expected = before.clone();
        expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].name = Some(CJK.into());
        assert_eq!(app(&mut h).root_project(), &expected);
        assert!(painted(&h, CJK, h.get_by_label(CJK).rect()));
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        app(&mut h).state.run(Action::Redo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &expected);
    }
    ct_i18n::set_language(Language::English);
}
