use super::*;
use ct_app::ui::properties::commands::{Command, Property};

pub(super) fn run() {
    let (mut h, id) = fresh(Language::English, false);
    app(&mut h)
        .edit("Generated linear animation", |p| {
            let c = model_clip(p, id);
            c.transform.position.keyframes = vec![
                ct_model::Keyframe {
                    time: Time::ZERO,
                    value: [0.0, 0.0],
                    easing: ct_model::Easing::Linear,
                },
                ct_model::Keyframe {
                    time: secs(2),
                    value: [100.0, 0.0],
                    easing: ct_model::Easing::Linear,
                },
            ];
            Ok(())
        })
        .unwrap();
    h.run_idle();
    let before = app(&mut h).project().clone();
    let revision = app(&mut h).doc.editor.revision();
    let undo = app(&mut h).doc.editor.undo_id();
    for (at, expected, key) in [
        (Time::ZERO, 0.0, true),
        (secs(1), 50.0, false),
        (secs(2), 100.0, true),
    ] {
        app(&mut h).state.playhead = at;
        app(&mut h).player.seek(at);
        h.run_idle();
        assert_eq!(
            shown_x(&h),
            expected,
            "playhead context is not cached with the clip"
        );
        let command = if key {
            Command::RemoveKey(Property::Position)
        } else {
            Command::AddKey(Property::Position)
        };
        let label = ct_i18n::tr!(
            "palette-property-axis-key",
            command = command.label(),
            axis = "X"
        );
        h.get_by_role_and_label(Role::Button, &label);
        assert_eq!(app(&mut h).doc.editor.revision(), revision);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert_eq!(app(&mut h).project(), &before);
    }
    app(&mut h)
        .edit("Lock inspector owner", |p| {
            p.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
    h.run_idle();
    let locked = app(&mut h).project().clone();
    let lock_undo = app(&mut h).doc.editor.undo_id();
    let x = h
        .get_all_by(|n| {
            n.role() == Role::SpinButton && n.value().is_some_and(|v| v.ends_with(" px"))
        })
        .next()
        .unwrap();
    assert!(
        x.accesskit_node().is_disabled(),
        "track locks are live context outside the clip snapshot"
    );
    let from = x.rect().center();
    drag_between(&mut h, from, from + egui::vec2(25.0, 0.0));
    h.run_idle();
    assert_eq!(app(&mut h).project(), &locked);
    assert_eq!(app(&mut h).doc.editor.undo_id(), lock_undo);
    history(&mut h, Action::Undo, &before);
    let x = h
        .get_all_by(|n| {
            n.role() == Role::SpinButton && n.value().is_some_and(|v| v.ends_with(" px"))
        })
        .next()
        .unwrap();
    assert!(!x.accesskit_node().is_disabled());
    assert_eq!(shown_x(&h), 100.0);
}
