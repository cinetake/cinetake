//! Actual exposure pointer state must not migrate to a new selected owner.
use super::*;
use ct_app::document::Document;
use ct_model::{Group, Timeline, effects::MotionBlur};

fn begin_held_change(h: &mut Harness<'static, Option<EditorApp>>) -> egui::Pos2 {
    let label = ct_i18n::tr("fx-motion-exposure");
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_idle();
    let before = app(h).root_project().clone();
    let start = h
        .get_by_role_and_label(Role::SpinButton, &label)
        .rect()
        .center();
    h.event(egui::Event::PointerMoved(start));
    h.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    let held = start + egui::vec2(35.0, 0.0);
    h.event(egui::Event::PointerMoved(held));
    h.run_steps(1);
    assert_ne!(
        app(h).root_project(),
        &before,
        "actual held exposure edit prerequisite"
    );
    // Retire the model transaction deliberately. This isolates stale widget
    // interaction identity from unrelated unfinished-history replacement rules.
    app(h).finish_live_edit();
    held
}

fn keep_new_owner_unchanged(
    h: &mut Harness<'static, Option<EditorApp>>,
    held: egui::Pos2,
    expected: &ct_model::Project,
    undo: Option<u64>,
) {
    let label = ct_i18n::tr("fx-motion-exposure");
    h.run_steps(1);
    h.get_by_role_and_label(Role::SpinButton, &label);
    assert_eq!(
        app(h).root_project(),
        expected,
        "new owner first frame does not inherit exposure"
    );
    assert_eq!(app(h).doc.editor.undo_id(), undo);
    let end = held + egui::vec2(35.0, 0.0);
    h.event(egui::Event::PointerMoved(end));
    h.run_steps(1);
    assert_eq!(
        app(h).root_project(),
        expected,
        "old held gesture delta must not edit the new owner"
    );
    assert_eq!(app(h).doc.editor.undo_id(), undo);
    h.event(egui::Event::PointerButton {
        pos: end,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_idle();
    assert_eq!(
        app(h).root_project(),
        expected,
        "old release is inert for the new owner"
    );
    assert_eq!(
        app(h).doc.editor.undo_id(),
        undo,
        "stale pointer adds no history"
    );
    h.render().expect("actual owner-switch generated GPU frame");
}

pub fn selection_flow() {
    let (mut h, first) = fixture(Language::English);
    click_label(&mut h, "Transform motion blur");
    let second = app(&mut h)
        .edit("Generated second owner", |p| {
            let mut clip = p.timeline.clip(first).unwrap().clone();
            clip.start = Time::from_seconds(6.0);
            clip.effects.motion_blur = Some(MotionBlur {
                exposure: Time::from_millis(80),
                include_camera: false,
                include_content: false,
            });
            p.timeline.insert_clip(0, clip)
        })
        .unwrap();
    h.run_idle();
    let held = begin_held_change(&mut h);
    let first_exposure = exposure(&mut h, first);
    app(&mut h).state.selection = vec![second];
    let expected = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    keep_new_owner_unchanged(&mut h, held, &expected, undo);
    assert_eq!(exposure(&mut h, first), first_exposure);
    assert_eq!(exposure(&mut h, second), Time::from_millis(80));
}

pub fn document_flow() {
    let (mut h, id) = fixture(Language::English);
    click_label(&mut h, "Transform motion blur");
    let held = begin_held_change(&mut h);
    let old_instance = app(&mut h).doc.instance_id();
    let mut replacement = app(&mut h).root_project().clone();
    mutable_clip(&mut replacement, id).effects.motion_blur = Some(MotionBlur {
        exposure: Time::from_millis(80),
        include_camera: false,
        include_content: false,
    });
    app(&mut h).doc = Document::new(replacement.clone(), None);
    assert_ne!(app(&mut h).doc.instance_id(), old_instance);
    app(&mut h).state.selection = vec![id];
    let undo = app(&mut h).doc.editor.undo_id();
    keep_new_owner_unchanged(&mut h, held, &replacement, undo);
    assert_eq!(exposure(&mut h, id), Time::from_millis(80));
}

pub fn focused_reused_id_flow() {
    let (mut h, root_id) = fixture(Language::English);
    click_label(&mut h, "Transform motion blur");
    let group = app(&mut h)
        .edit("Generated local owner", |p| {
            let mut child = p.timeline.clip(root_id).unwrap().clone();
            child.effects.motion_blur = Some(MotionBlur {
                exposure: Time::from_millis(80),
                include_camera: false,
                include_content: false,
            });
            let mut timeline = Timeline::with_tracks(p.timeline.tracks.len());
            let local_id = timeline.insert_clip(0, child).unwrap();
            assert_eq!(local_id, root_id, "literal reused local ID prerequisite");
            let duration = Time::from_seconds(5.0);
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::from_seconds(6.0),
                    duration,
                    ClipSource::Group(Box::new(Group::new(timeline))),
                    Time::ZERO,
                    Some(duration),
                ),
            )
        })
        .unwrap();
    h.run_idle();
    let held = begin_held_change(&mut h);
    assert!(app(&mut h).doc.editor.focus(vec![group]));
    ct_app::ui::groups::sync(app(&mut h));
    app(&mut h).state.selection = vec![root_id];
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    let expected = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    keep_new_owner_unchanged(&mut h, held, &expected, undo);
    assert_eq!(exposure(&mut h, root_id), Time::from_millis(80));
}
