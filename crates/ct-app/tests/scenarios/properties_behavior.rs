//! Actual inspector controls; generated model only, playback disabled.
use super::*;
use ct_i18n::tr;
use ct_model::{Clip, ClipId, ClipSource, Group, Project, Speed, Time, Timeline};
use egui::accesskit::Role;

#[path = "properties_behavior/context.rs"]
mod context;
#[path = "properties_behavior/gestures.rs"]
mod gestures;
#[path = "properties_behavior/timing.rs"]
mod timing;

type H = Harness<'static, Option<EditorApp>>;

pub fn typing() {
    gestures::typing();
}
pub fn pointer() {
    gestures::pointer();
}
pub fn timing() {
    timing::run();
}
pub fn context() {
    context::run();
}

fn fresh(language: Language, group: bool) -> (H, ClipId) {
    let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1440.0, 1200.0));
    h.run_idle();
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
    project.timeline = Timeline::with_tracks(1);
    let source = if group {
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    secs(12),
                    ClipSource::Color([30, 90, 150, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        ClipSource::Group(Box::new(Group::new(child)))
    } else {
        ClipSource::Color([30, 90, 150, 255])
    };
    let mut clip = Clip::new(
        Time::ZERO,
        secs(6),
        source,
        if group { secs(1) } else { Time::ZERO },
        group.then_some(secs(12)),
    );
    clip.name = Some("Inspector original".into());
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.validate().unwrap();
    app(&mut h)
        .edit("Generated inspector fixture", |p| {
            *p = project;
            Ok(())
        })
        .unwrap();
    let a = app(&mut h);
    a.settings.show_tools = false;
    a.settings.show_properties = true;
    a.state.selection = vec![id];
    a.state.playhead = Time::ZERO;
    a.state.timeline.snapping = false;
    h.run_idle();
    (h, id)
}

fn secs(n: i64) -> Time {
    Time::from_millis(n * 1000)
}

fn clip(h: &mut H, id: ClipId) -> Clip {
    app(h).project().timeline.clip(id).unwrap().clone()
}

fn history(h: &mut H, action: Action, expected: &Project) {
    app(h).state.run(action);
    h.run_idle();
    assert_eq!(
        app(h).project(),
        expected,
        "one inspector gesture is one history step"
    );
}

fn number(h: &H, key: &str) -> f64 {
    let label = tr(key);
    h.get_by_role_and_label(Role::SpinButton, &label)
        .accesskit_node()
        .numeric_value()
        .expect("actual numeric field")
}

fn set_number(h: &mut H, key: &str, value: f64) {
    let label = tr(key);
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
    h.step();
}

fn replace_text(h: &mut H, text: &str) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text(text.into()));
    h.step();
}

fn pointer_event(h: &mut H, pos: egui::Pos2, pressed: bool) {
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    h.step();
}

// Position X/Y are the only pixel-suffixed numeric fields in this Color fixture.
fn x_rect(h: &H) -> egui::Rect {
    h.get_all_by(|n| n.role() == Role::SpinButton && n.value().is_some_and(|v| v.ends_with(" px")))
        .next()
        .expect("position X field")
        .rect()
}

fn shown_x(h: &H) -> f64 {
    h.get_all_by(|n| n.role() == Role::SpinButton && n.value().is_some_and(|v| v.ends_with(" px")))
        .next()
        .expect("position X field")
        .accesskit_node()
        .numeric_value()
        .unwrap()
}

fn model_clip(project: &mut Project, id: ClipId) -> &mut Clip {
    let at = project.timeline.find(id).unwrap();
    &mut project.timeline.tracks[at.track].clips[at.index]
}
