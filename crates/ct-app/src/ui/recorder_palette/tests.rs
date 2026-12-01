use super::*;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[test]
fn holding_enter_never_supplies_a_second_discard_confirmation() {
    let mut state = State::default();
    state.open();
    state.query = BarCommand::Discard.label();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 340.0))
        .build_ui_state(
            |ui, data: &mut (State, usize)| {
                if show(ui, &mut data.0, Phase::Recording, data.1 > 0).is_some() {
                    data.1 += 1;
                }
            },
            (state, 0),
        );
    harness.run();
    harness.event(egui::Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    assert!(harness.ctx.input(|input| input.key_down(Key::Enter)));
    assert_eq!(harness.state().1, 1, "first activation arms confirmation");
    harness.event(egui::Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: true,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    assert_eq!(
        harness.state().1,
        1,
        "key repeat must not confirm discarding the take"
    );
}

#[test]
fn commands_are_eligible_only_for_their_recording_phase() {
    for command in BarCommand::ALL {
        assert_eq!(
            command.enabled(Phase::Countdown),
            command == BarCommand::Cancel
        );
    }
    assert!(BarCommand::Pause.enabled(Phase::Recording));
    assert!(!BarCommand::Resume.enabled(Phase::Recording));
    assert!(!BarCommand::Marker.enabled(Phase::Paused));
    for command in [BarCommand::Resume, BarCommand::Stop, BarCommand::Discard] {
        assert!(command.enabled(Phase::Paused));
    }
}

#[test]
fn search_dispatches_the_visible_command_and_escape_only_closes_search() {
    let mut state = State::default();
    state.open();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 340.0))
        .build_ui_state(
            |ui, data: &mut (State, Phase, Vec<BarCommand>)| {
                if let Some(command) = show(ui, &mut data.0, data.1, false) {
                    data.2.push(command);
                }
            },
            (state, Phase::Paused, Vec::new()),
        );
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, &BarCommand::Marker.label())
            .accesskit_node()
            .is_disabled()
    );
    harness.state_mut().0.query = BarCommand::Resume.label();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, &BarCommand::Resume.label())
        .click();
    harness.run();
    assert_eq!(harness.state().2, [BarCommand::Resume]);
    assert!(!harness.state().0.is_open());
    harness.state_mut().0.open();
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.state().0.is_open());
    assert_eq!(
        harness.state().2,
        [BarCommand::Resume],
        "Escape does not stop or discard a take"
    );
}

#[test]
fn discard_keeps_search_open_for_the_adapters_confirmation() {
    let mut state = State::default();
    state.open();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 340.0))
        .build_ui_state(
            |ui, state| {
                let _ = show(ui, state, Phase::Recording, false);
            },
            state,
        );
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, &BarCommand::Discard.label())
        .click();
    harness.run();
    assert!(harness.state().is_open());
}

#[test]
fn searched_recording_tool_names_return_the_individually_chosen_intent() {
    let mut h = Harness::builder()
        .with_size(egui::vec2(540.0, 340.0))
        .build_ui_state(
            |ui, data: &mut (State, Option<BarCommand>)| {
                if let Some(command) = show(ui, &mut data.0, Phase::Recording, false) {
                    data.1 = Some(command);
                }
            },
            (State::default(), None),
        );
    for key in [
        "recorder-draw-pointer",
        "recorder-draw-pen",
        "annotation-arrow",
        "shape-rectangle",
        "effect-highlight",
        "effect-pixelate",
    ] {
        let label = tr(key);
        let (state, chosen) = h.state_mut();
        *chosen = None;
        state.open();
        state.query = label.clone();
        h.run();
        let button = h.get_by_role_and_label(egui::accesskit::Role::Button, &label);
        assert!(!button.accesskit_node().is_disabled());
        button.click();
        h.run();
        let command = h
            .state()
            .1
            .expect("a tool actuates its exact search result");
        assert_eq!(command.label(), label);
        assert_ne!(command, BarCommand::DrawingTools);
        assert!(!h.state().0.is_open());
    }
}

#[test]
fn recording_search_exposes_disabled_drawing_undo_and_hide_without_any_drawings() {
    let mut h = Harness::builder()
        .with_size(egui::vec2(540.0, 340.0))
        .build_ui_state(
            |ui, state| {
                assert!(show(ui, state, Phase::Recording, false).is_none());
            },
            State::default(),
        );
    for key in ["recorder-draw-undo", "recorder-draw-clear"] {
        let label = tr(key);
        h.state_mut().open();
        h.state_mut().query = label.clone();
        h.run();
        assert!(
            h.get_by_role_and_label(egui::accesskit::Role::Button, &label)
                .accesskit_node()
                .is_disabled(),
            "{label}"
        );
        h.key_press(Key::Enter);
        h.run();
        assert!(h.state().is_open());
    }
}
