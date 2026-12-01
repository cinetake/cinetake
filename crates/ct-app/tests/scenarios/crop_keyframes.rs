use super::*;
use ct_model::{Clip, ClipSource, Time};
use egui::accesskit::Role;

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .edit("Crop keyframes fixture", |project| {
            project.settings.canvas = [800, 600];
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Color([30, 160, 225, 255]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.6;
            project.timeline.insert_clip(0, clip)
        })
        .unwrap();
    app(&mut h).state.selection = vec![id];
    h.run_idle();
    let before = app(&mut h).project().clone();
    h.get_by_label("Add crop keyframe").click();
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .crop
            .has_keyframe_at(Time::ZERO)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    let at = Time::from_seconds(2.0);
    app(&mut h).state.playhead = at;
    app(&mut h).player.seek(at);
    h.get_by_role_and_label(Role::Button, "Crop").click();
    h.run_idle();
    let before_drag = app(&mut h).project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let from = h.get_by_label("Crop left").rect().center();
    drag_between(&mut h, from, from + egui::vec2(35.0, 0.0));
    h.run_idle();
    let animated = app(&mut h).project().clone();
    let crop = &animated.timeline.clip(id).unwrap().transform.crop;
    assert_eq!(crop.keyframes.len(), 2);
    assert_eq!(crop.at(Time::ZERO), [0.0; 4]);
    assert!(crop.at(at)[0] > 0.05);
    assert_eq!(&crop.at(at)[1..], &[0.0; 3]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before_drag);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "one drag is one undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    h.get_by_label("Previous crop keyframe").click();
    h.run_idle();
    assert_eq!(app(&mut h).state.playhead, Time::ZERO);
    h.get_by_role_and_label(Role::ComboBox, "Crop easing")
        .click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Linear").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .crop
            .keyframes[0]
            .easing,
        ct_model::Easing::Linear
    );
    h.get_by_label("Next crop keyframe").click();
    h.run_idle();
    assert_eq!(app(&mut h).state.playhead, at);
    let saved = app(&mut h).project().to_json(None).unwrap();
    let loaded = ct_model::Project::from_json(&saved, None).unwrap();
    assert_eq!(&loaded, app(&mut h).project());
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("block1-crop-keyframes-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    let before_reset = app(&mut h).project().clone();
    h.get_by_label("Reset crop").click();
    h.run_idle();
    let crop = &app(&mut h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .transform
        .crop;
    assert!(!crop.is_animated());
    assert_eq!(crop.value, [0.0; 4]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before_reset);
    let at = Time::from_seconds(1.0);
    app(&mut h).state.playhead = at;
    app(&mut h).player.seek(at);
    h.run_idle();
    let before_number = app(&mut h).project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let from = h
        .get_by_role_and_label(Role::SpinButton, "Left")
        .rect()
        .center();
    app(&mut h).player.play();
    drag_between(&mut h, from, from + egui::vec2(40.0, 0.0));
    assert!(
        !app(&mut h).player.is_playing(),
        "editing crop pauses playback instead of recording a key every frame"
    );
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .crop
            .keyframes
            .len(),
        3
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before_number);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).edit("Lock crop fixture", |project| {
        let at = project.timeline.find(id).unwrap();
        project.timeline.tracks[at.track].locked = true;
        Ok(())
    });
    let locked = app(&mut h).project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let toggle = ct_app::ui::properties::crop::Command::Toggle;
    assert!(!toggle.enabled(app(&mut h)));
    toggle.execute(app(&mut h));
    assert_eq!(app(&mut h).project(), &locked);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
}
