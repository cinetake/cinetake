//! Existing timing controls must preserve an imported cue's animation phase.
use super::*;
use ct_model::Time;
use ct_model::captions::{Caption, CaptionFade};

fn cue(h: &mut Harness<'static, Option<EditorApp>>) -> Caption {
    app(h).project().timeline.captions.cues[0].clone()
}

fn undo_to(h: &mut Harness<'static, Option<EditorApp>>, expected: &Caption) {
    app(h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(&cue(h), expected, "one gesture must be one Undo");
}

fn check_trim(original: &Caption, changed: &Caption) {
    let offset = changed.start - original.start;
    assert!(offset > Time::ZERO && offset < Time::from_millis(200));
    let expected = offset.as_seconds() as f32 / 0.2;
    let actual = changed.fade.as_ref().unwrap().opacity_at(Time::ZERO);
    assert!(
        (actual - expected).abs() < 1e-5,
        "trim restarted fade: {actual} vs {expected}"
    );
}

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .edit("Generated caption phase fixture", |project| {
            let id = project.timeline.captions.add(
                Time::from_seconds(1.0),
                Time::from_seconds(3.0),
                "Phase fixture".into(),
            );
            project.timeline.captions.cue_mut(id).unwrap().fade =
                Some(CaptionFade::preset(Time::from_seconds(2.0)));
            Ok(id)
        })
        .unwrap();
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Captions;
    app(&mut h).settings.show_tools = true;
    app(&mut h).state.timeline.captions.selected = Some(id);
    app(&mut h).state.timeline.pixels_per_second = 400.0;
    h.run_idle();
    let original = cue(&mut h);

    let start = h
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, "Start (seconds)")
        .rect()
        .center();
    drag_between(&mut h, start, start + egui::vec2(10.0, 0.0));
    h.run_idle();
    app(&mut h).finish_live_edit();
    let trimmed = cue(&mut h);
    check_trim(&original, &trimmed);
    undo_to(&mut h, &original);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(cue(&mut h), trimmed);
    undo_to(&mut h, &original);

    let label = "Caption: Phase fixture";
    let edge = h.get_by_label(label).rect().left_center() + egui::vec2(2.0, 0.0);
    drag_between(&mut h, edge, edge + egui::vec2(40.0, 0.0));
    h.run_idle();
    check_trim(&original, &cue(&mut h));
    undo_to(&mut h, &original);

    let center = h.get_by_label(label).rect().center();
    drag_between(&mut h, center, center - egui::vec2(200.0, 0.0));
    h.run_idle();
    let moved = cue(&mut h);
    assert_eq!(moved.start, Time::from_millis(500));
    assert_eq!(moved.end, Time::from_millis(2500));
    assert_eq!(
        moved.fade, original.fade,
        "whole-cue movement keeps its local clock"
    );
    undo_to(&mut h, &original);
}
