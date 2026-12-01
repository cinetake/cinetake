//! Input-order guards using the real palette and only in-memory commands.

use super::*;
use crate::actions::Action;
use crate::palette_commands::Command;

fn replacement(query: &str, paste: bool) -> Event {
    if paste {
        Event::Paste(query.to_owned())
    } else {
        Event::Text(query.to_owned())
    }
}

fn assert_batch(events: &[Event], query: &str, key: Key) {
    assert!(events.iter().any(|event| match event {
        Event::Text(text) | Event::Paste(text) => text == query,
        _ => false,
    }));
    assert!(events.iter().any(|event| matches!(event,
        Event::Key { key: received, pressed: true, .. } if *received == key
    )));
}

#[test]
fn disabled_new_match_and_enter_do_not_execute_the_previous_command() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for paste in [false, true] {
        let mut fixture = Fixture::new();
        let query = CanvasCommand::ClosePreview.label();
        let results = matches(&fixture.app, &query);
        assert_eq!(results.len(), 1, "the new query must be unambiguous");
        assert!(matches!(
            results[0],
            Entry::Command(Command::Canvas(CanvasCommand::ClosePreview))
        ));
        assert!(!results[0].enabled(&fixture.app));
        let mut events = vec![replacement(&query, paste)];
        events.extend(keys(Key::Enter, Modifiers::NONE));
        let received = fixture.frame(events, Modifiers::NONE);
        assert_batch(&received, &query, Key::Enter);
        let state = fixture
            .app
            .state
            .palette
            .as_ref()
            .expect("disabled stays open");
        assert_eq!(state.query, query);
        assert_eq!(state.selected, 0);
        assert!(!fixture.app.state.canvas.safe_areas);
        assert!(fixture.app.state.canvas.snap_guides);
        assert!(fixture.app.preview.is_none());
        fixture.assert_pristine();
    }
}

#[test]
fn text_navigation_uses_the_new_results_before_same_or_next_frame_enter() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for paste in [false, true] {
        for key in [Key::ArrowDown, Key::ArrowUp] {
            for enter_now in [false, true] {
                let mut fixture = Fixture::new();
                let query = "Zoom Timeline";
                let results = matches(&fixture.app, query);
                assert_eq!(results.len(), 3, "this query contains only timeline zooms");
                assert!(results.iter().all(|entry| matches!(
                    entry,
                    Entry::Command(Command::Action(
                        Action::TimelineZoomIn | Action::TimelineZoomOut | Action::TimelineZoomFit
                    ))
                )));
                let index = if key == Key::ArrowDown {
                    1
                } else {
                    results.len() - 1
                };
                // Guard the actual catalog before dispatch: no file/device command
                // may become the intended result if matching or labels change.
                let factor = match results[index] {
                    Entry::Command(Command::Action(Action::TimelineZoomIn)) => 1.5,
                    Entry::Command(Command::Action(Action::TimelineZoomOut)) => 1.0 / 1.5,
                    _ => panic!("the navigation target needs an observable in-memory zoom"),
                };
                assert!(results[index].enabled(&fixture.app));
                let before = fixture.app.state.timeline.pixels_per_second;
                let mut events = vec![replacement(query, paste)];
                events.extend(keys(key, Modifiers::NONE));
                if enter_now {
                    events.extend(keys(Key::Enter, Modifiers::NONE));
                }
                let received = fixture.frame(events, Modifiers::NONE);
                assert_batch(&received, query, key);
                if enter_now {
                    assert_batch(&received, query, Key::Enter);
                } else {
                    let state = fixture
                        .app
                        .state
                        .palette
                        .as_ref()
                        .expect("navigation stays open");
                    assert_eq!(state.query, query);
                    assert_eq!(
                        state.selected, index,
                        "navigation follows the new query reset"
                    );
                    assert_eq!(fixture.app.state.timeline.pixels_per_second, before);
                    fixture.frame(keys(Key::Enter, Modifiers::NONE), Modifiers::NONE);
                }
                assert!(fixture.app.state.palette.is_none());
                assert_eq!(
                    fixture.app.state.timeline.pixels_per_second,
                    before * factor
                );
                assert!(!fixture.app.state.canvas.safe_areas);
                assert!(fixture.app.state.canvas.snap_guides);
                fixture.assert_pristine();
            }
        }
    }
}

#[test]
fn stale_selection_is_clamped_before_navigation_and_empty_results_are_safe() {
    if crate::isolated_ui_test::run() {
        return;
    }
    // Deliberate defensive state injection; this is not a claim that keyboard
    // navigation can itself produce usize::MAX in a valid result list.
    for key in [Key::ArrowDown, Key::ArrowUp] {
        for empty in [false, true] {
            let mut fixture = Fixture::new();
            let state = fixture.app.state.palette.as_mut().unwrap();
            state.selected = usize::MAX;
            if empty {
                state.query = "no-command-xyzqv-742".to_owned();
            }
            let query = state.query.clone();
            assert_eq!(matches(&fixture.app, &query).len(), usize::from(!empty));
            let mut events = keys(key, Modifiers::NONE);
            events.extend(keys(Key::Enter, Modifiers::NONE));
            fixture.frame(events, Modifiers::NONE);
            if empty {
                let state = fixture
                    .app
                    .state
                    .palette
                    .as_ref()
                    .expect("no result stays open");
                assert_eq!(state.query, query);
                assert_eq!(state.selected, 0);
                assert!(!fixture.app.state.canvas.safe_areas);
            } else {
                assert!(fixture.app.state.palette.is_none());
                assert!(
                    fixture.app.state.canvas.safe_areas,
                    "the only safe command ran"
                );
            }
            assert!(fixture.app.state.canvas.snap_guides);
            fixture.assert_pristine();
        }
    }
}
