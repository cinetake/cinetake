//! Real palette input routing with multiple events in one egui frame.

mod controls;

use super::*;
use crate::settings::Settings;
use crate::ui::canvas::commands::Command as CanvasCommand;
use egui::{Event, Pos2, RawInput, Rect};

struct Fixture {
    ctx: Context,
    app: EditorApp,
    time: f64,
    project: ct_model::Project,
    settings: Settings,
}

impl Fixture {
    fn new() -> Self {
        let ctx = Context::default();
        let mut app = EditorApp::new_with_audio(
            &ctx,
            Settings {
                language: Some(ct_i18n::Language::English),
                ..Settings::default()
            },
            None,
            None,
            || None,
        );
        app.state.canvas.safe_areas = false;
        app.state.canvas.snap_guides = true;
        let old = CanvasCommand::ToggleSafeAreas.label();
        assert!(CanvasCommand::ToggleSafeAreas.enabled(&app));
        assert!(CanvasCommand::ToggleSnapGuides.enabled(&app));
        assert_eq!(matches(&app, &old).len(), 1);
        assert_eq!(
            matches(&app, &CanvasCommand::ToggleSnapGuides.label()).len(),
            1
        );
        app.state.palette = Some(PaletteState {
            query: old.clone(),
            ..PaletteState::default()
        });
        let project = app.root_project().clone();
        let settings = app.settings.clone();
        let mut fixture = Self {
            ctx,
            app,
            time: 0.0,
            project,
            settings,
        };
        // The actual palette establishes its TextEdit and focus before input.
        for _ in 0..3 {
            fixture.frame(Vec::new(), Modifiers::NONE);
        }
        fixture.frame(keys(Key::A, Modifiers::COMMAND), Modifiers::COMMAND);
        let focused = fixture
            .ctx
            .memory(|memory| memory.focused())
            .expect("the actual palette query owns keyboard focus");
        let selection = egui::text_edit::TextEditState::load(&fixture.ctx, focused)
            .expect("the focused widget is the real TextEdit")
            .cursor
            .char_range()
            .expect("select-all created a text selection")
            .as_sorted_char_range();
        assert_eq!(selection.start.0, 0);
        assert_eq!(selection.end.0, old.chars().count());
        fixture
    }

    fn frame(&mut self, mut events: Vec<Event>, modifiers: Modifiers) -> Vec<Event> {
        self.time += 1.0 / 60.0;
        events.insert(0, Event::ModifiersChanged(modifiers));
        let mut received = None;
        let output = self.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 720.0))),
                time: Some(self.time),
                events,
                ..RawInput::default()
            },
            |ui| {
                if received.is_none() {
                    received = Some(ui.input(|input| input.events.clone()));
                }
                // No full EditorApp::show, native window, playback output or devices.
                show(ui.ctx(), &mut self.app);
            },
        );
        output.drop_without_applying_deltas();
        received.expect("one actual egui frame was evaluated")
    }

    fn assert_pristine(&self) {
        assert_eq!(self.app.root_project(), &self.project);
        assert_eq!(self.app.settings, self.settings);
        assert!(!self.app.doc.is_dirty());
        assert!(!self.app.doc.editor.can_undo());
        assert!(self.app.media.entries().is_empty());
        assert!(self.app.window_handle.is_none());
    }

    fn assert_latest_command(&self) {
        assert!(self.app.state.palette.is_none());
        assert!(
            !self.app.state.canvas.safe_areas,
            "Enter must not run the command from the previous query"
        );
        assert!(
            !self.app.state.canvas.snap_guides,
            "Enter must run the command matching the text received in this frame"
        );
        self.assert_pristine();
    }
}

fn keys(key: Key, modifiers: Modifiers) -> Vec<Event> {
    [true, false]
        .into_iter()
        .map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
        .collect()
}

fn same_frame(paste: bool) {
    let mut fixture = Fixture::new();
    let query = CanvasCommand::ToggleSnapGuides.label();
    let text = if paste {
        Event::Paste(query.clone())
    } else {
        Event::Text(query.clone())
    };
    let mut events = vec![text];
    events.extend(keys(Key::Enter, Modifiers::NONE));
    let received = fixture.frame(events, Modifiers::NONE);
    assert!(received.iter().any(|event| match event {
        Event::Text(text) => !paste && text == &query,
        Event::Paste(text) => paste && text == &query,
        _ => false,
    }));
    assert!(received.iter().any(|event| matches!(
        event,
        Event::Key {
            key: Key::Enter,
            pressed: true,
            ..
        }
    )));
    fixture.assert_latest_command();
}

#[test]
fn text_and_enter_in_one_frame_execute_the_latest_query() {
    if crate::isolated_ui_test::run() {
        return;
    }
    same_frame(false);
}

#[test]
fn paste_and_enter_in_one_frame_execute_the_latest_query() {
    if crate::isolated_ui_test::run() {
        return;
    }
    same_frame(true);
}

#[test]
fn no_match_and_enter_in_one_frame_do_not_run_the_previous_query() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let query = "no-command-xyzqv-742";
    assert!(matches(&fixture.app, query).is_empty());
    let mut events = vec![Event::Text(query.to_owned())];
    events.extend(keys(Key::Enter, Modifiers::NONE));
    fixture.frame(events, Modifiers::NONE);
    let state = fixture.app.state.palette.as_ref().expect("no command ran");
    assert_eq!(state.query, query);
    assert!(!fixture.app.state.canvas.safe_areas);
    assert!(fixture.app.state.canvas.snap_guides);
    fixture.assert_pristine();
}

#[test]
fn text_or_paste_then_enter_in_separate_frames_control() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for paste in [false, true] {
        let mut fixture = Fixture::new();
        let query = CanvasCommand::ToggleSnapGuides.label();
        let event = if paste {
            Event::Paste(query.clone())
        } else {
            Event::Text(query.clone())
        };
        fixture.frame(vec![event], Modifiers::NONE);
        assert_eq!(fixture.app.state.palette.as_ref().unwrap().query, query);
        assert!(!fixture.app.state.canvas.safe_areas);
        assert!(fixture.app.state.canvas.snap_guides);
        fixture.frame(keys(Key::Enter, Modifiers::NONE), Modifiers::NONE);
        fixture.assert_latest_command();
    }
}
