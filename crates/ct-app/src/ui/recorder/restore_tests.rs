//! Real Begin and finalizer adoption, with generated input and completed stand-in work.

use super::*;
use egui::{Context, RawInput, Rect, ViewportCommand, ViewportId, pos2, vec2};

#[path = "restore_tests/fixture.rs"]
mod fixture;
use fixture::*;

#[test]
fn pending_zoom_at_begin_restores_the_original_editor_bounds() {
    let fixture = Fixture::begin(1.0, 1.25);
    let (commands, zoom) = fixture.finish(Operation::Discard, 1.25, false);
    assert_restored(commands, zoom);
}

#[test]
fn zoom_changed_during_recording_keeps_the_saved_editor_bounds_on_stop() {
    let fixture = Fixture::begin(1.0, 1.0);
    let (commands, zoom) = fixture.finish(Operation::Stop, 1.5, false);
    assert_restored(commands, zoom);
}

#[test]
fn keyboard_zoom_in_the_finalizer_frame_commits_only_final_pass_geometry() {
    let fixture = Fixture::begin(1.0, 1.0);
    let (commands, zoom) = fixture.finish(Operation::Discard, 1.0, true);
    assert_eq!(zoom, 1.1);
    assert_restored(commands, zoom);
}

#[test]
fn unchanged_zoom_retains_the_complete_restore_command_order() {
    let fixture = Fixture::begin(1.25, 1.25);
    let (commands, zoom) = fixture.finish(Operation::Discard, 1.25, false);
    assert_restored(commands, zoom);
}

fn assert_restored(commands: Vec<ViewportCommand>, zoom: f32) {
    let [
        ViewportCommand::WindowLevel(egui::WindowLevel::Normal),
        ViewportCommand::Decorations(true),
        ViewportCommand::InnerSize(size),
        ViewportCommand::OuterPosition(position),
        ViewportCommand::Focus,
    ] = commands.as_slice()
    else {
        panic!("unexpected full restore command sequence: {commands:?}")
    };
    let scale = NATIVE * zoom;
    assert_eq!(
        (*size * scale).round(),
        inner().size(),
        "restore physical client extent"
    );
    assert_eq!(
        (*position * scale).round(),
        outer().min,
        "restore physical outer origin"
    );
}
