use super::super::*;
use crate::ui::recorder::{BarAction, command_action};
use crate::ui::recorder_palette::{self, BarCommand, DrawingCommand, Phase, State};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[derive(Default)]
struct View {
    search: State,
    drawings: DrawingControls,
    writes: Vec<DrawingEvent>,
    paused: bool,
    fail: bool,
}

fn session() -> Harness<'static, View> {
    let mut v = View::default();
    for id in [31, 43] {
        let drawing = Drawing {
            tool: DrawingTool::Rectangle,
            from: [11.0, 12.0],
            to: [38.0, 42.0],
            color: [64, 210, 32, 255],
            width: 4.0,
            amount: 0.5,
            points: Vec::new(),
        };
        v.drawings
            .persist(DrawingEvent::Add { id, drawing }, Instant::now(), |_, _| {
                Ok(Some(Time::ZERO))
            });
    }
    Harness::builder()
        .with_size(egui::vec2(560.0, 340.0))
        .build_ui_state(
            |ui, data: &mut View| {
                let phase = if data.paused {
                    Phase::Paused
                } else {
                    Phase::Recording
                };
                if data.search.is_open() {
                    data.drawings.close_tools();
                }
                let Some(chosen) = recorder_palette::show_with_drawings(
                    ui,
                    &mut data.search,
                    phase,
                    false,
                    |cmd| data.drawings.can_apply(cmd),
                ) else {
                    return;
                };
                let Some(BarAction::Drawing(action)) = command_action(chosen, phase, None) else {
                    panic!("chosen drawing command must reach the recording adapter");
                };
                data.drawings
                    .apply_from_palette(action, data.paused, |_, event| {
                        data.writes.push(event);
                        if data.fail {
                            Err(std::io::Error::other("test sink failure"))
                        } else {
                            Ok(Some(Time::ZERO))
                        }
                    });
            },
            v,
        )
}

fn search(h: &mut Harness<'_, View>, key: &str, enabled: bool) {
    let label = ct_i18n::tr(key);
    h.state_mut().search.open();
    h.state_mut().search.query = label.clone();
    h.run();
    let row = h.get_by_role_and_label(egui::accesskit::Role::Button, &label);
    assert_eq!(!row.accesskit_node().is_disabled(), enabled, "{label}");
    if enabled {
        row.click();
    } else {
        h.key_press(egui::Key::Enter);
    }
    h.run();
    assert_eq!(h.state().search.is_open(), !enabled);
}

#[test]
fn local_search_hides_at_the_current_time_and_still_undoes_the_last_historical_id() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut h = session();
    h.state_mut().fail = true;
    search(&mut h, "recorder-draw-clear", true);
    assert!(
        h.state().drawings.open,
        "the failed write is visible after search closes"
    );
    assert_eq!(h.state().drawings.tool, None);
    assert_eq!(h.state().drawings.objects.len(), 2);
    assert_eq!(h.state().drawings.history, [31, 43]);
    assert_eq!(
        h.state().drawings.error.as_deref(),
        Some("test sink failure")
    );
    h.state_mut().fail = false;
    search(&mut h, "recorder-draw-clear", true);
    assert!(h.state().drawings.objects.is_empty());
    assert_eq!(h.state().drawings.history, [31, 43]);
    search(&mut h, "recorder-draw-clear", false);
    search(&mut h, "recorder-draw-undo", true);
    assert_eq!(h.state().drawings.history, [31]);
    search(&mut h, "recorder-draw-undo", true);
    assert!(h.state().drawings.history.is_empty());
    search(&mut h, "recorder-draw-undo", false);
    assert_eq!(
        h.state().writes,
        [
            DrawingEvent::Clear,
            DrawingEvent::Clear,
            DrawingEvent::Remove { id: 43 },
            DrawingEvent::Remove { id: 31 },
        ]
    );
    assert!(h.state().drawings.pending.is_empty());
}

#[test]
fn each_searched_mode_activates_the_chosen_tool_without_recording_a_stroke() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut h = session();
    for (key, wanted) in [
        ("recorder-draw-pen", Some(DrawingTool::Pen)),
        ("annotation-arrow", Some(DrawingTool::Arrow)),
        ("shape-rectangle", Some(DrawingTool::Rectangle)),
        ("effect-highlight", Some(DrawingTool::Highlight)),
        ("effect-pixelate", Some(DrawingTool::Pixelate)),
        ("recorder-draw-pointer", None),
    ] {
        search(&mut h, key, true);
        assert_eq!(h.state().drawings.tool, wanted);
        assert!(h.state().drawings.open);
        assert_eq!(h.state().drawings.width, 5.0);
        assert_eq!(h.state().drawings.block, 24.0);
        assert!(h.state().drawings.draft.is_none());
    }
    assert_eq!(h.state().drawings.history, [31, 43]);
    assert!(h.state().writes.is_empty());
}

#[test]
fn paused_or_countdown_cannot_apply_even_with_existing_drawing_objects() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut h = session();
    h.state_mut().paused = true;
    for (key, cmd) in [
        (
            "recorder-draw-pen",
            DrawingCommand::Mode(Some(DrawingTool::Pen)),
        ),
        ("recorder-draw-undo", DrawingCommand::UndoLast),
        ("recorder-draw-clear", DrawingCommand::HideAll),
    ] {
        search(&mut h, key, false);
        for phase in [Phase::Countdown, Phase::Paused] {
            assert_eq!(command_action(BarCommand::Drawing(cmd), phase, None), None);
        }
        h.state_mut()
            .drawings
            .apply_from_palette(cmd, true, |_, _| panic!("stale action wrote on pause"));
    }
    assert!(!h.state().drawings.open);
    assert_eq!(h.state().drawings.history, [31, 43]);
    assert_eq!(h.state().drawings.objects.len(), 2);
    assert!(h.state().writes.is_empty());
}
