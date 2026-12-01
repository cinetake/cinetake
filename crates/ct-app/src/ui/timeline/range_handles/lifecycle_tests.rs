//! Continuation contracts without a physical pointer or native input claims.
use super::*;

fn setup() -> (egui::Context, EditorApp, Geo) {
    let ctx = egui::Context::default();
    let mut app =
        EditorApp::new_with_audio(&ctx, crate::app::tests::settings(), None, None, || None);
    let geo = Geo {
        headers: Rect::from_min_max(pos2(0.0, 30.0), pos2(100.0, 150.0)),
        ruler: Rect::from_min_max(pos2(100.0, 0.0), pos2(600.0, 30.0)),
        tracks: Rect::from_min_max(pos2(100.0, 30.0), pos2(600.0, 150.0)),
        track_count: 2,
        rows: RowLayout::new([TRACK_HEIGHT; 2]),
        scroll_y: 0.0,
    };
    let range = (Time::from_seconds(1.0), Time::from_seconds(3.0));
    app.state.timeline.range = Some(range);
    app.state.timeline.pixels_per_second = 100.0;
    app.state.timeline.scroll_seconds = 0.0;
    app.state.timeline.snap_line = Some(Time::from_seconds(2.0));
    app.state.timeline.drag = Some(Drag::RangeEdge(RangeDrag {
        owner: Owner::of(&app),
        endpoint: Endpoint::Start,
        original: range,
        expected: range,
        press_x: 200.0,
        scroll: 0.0,
        zoom: 100.0,
        ruler: geo.ruler,
        moved: true,
    }));
    (ctx, app, geo)
}

#[test]
fn released_without_pointer_retires_controller_through_parent_dispatch() {
    let (ctx, mut app, geo) = setup();
    let range = app.state.timeline.range;
    let project = app.root_project().clone();
    let revision = app.doc.editor.revision();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        assert!(!ui.input(|input| input.pointer.primary_down()));
        assert!(ui.input(|input| input.pointer.interact_pos().is_none()));
        // The real parent dispatcher must reach the endpoint-specific release
        // path before its legacy generic pointer=None early return.
        super::super::continue_drag(ui, &mut app, &geo, None);
    });
    output.textures_delta.clear();
    assert!(app.state.timeline.drag.is_none());
    assert!(app.state.timeline.snap_line.is_none());
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.doc.editor.revision(), revision);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn held_without_pointer_retains_controller_but_release_none_cannot_keep_it() {
    let (ctx, mut app, geo) = setup();
    let range = app.state.timeline.range;
    let project = app.root_project().clone();
    let event = |pressed| egui::Event::PointerButton {
        pos: pos2(200.0, 24.0),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut output = ctx.run_ui(
        egui::RawInput {
            events: vec![event(true)],
            ..Default::default()
        },
        |ui| {
            assert!(ui.input(|input| input.pointer.primary_down()));
            super::super::continue_drag(ui, &mut app, &geo, None);
        },
    );
    output.textures_delta.clear();
    assert!(matches!(app.state.timeline.drag, Some(Drag::RangeEdge(_))));
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.state.timeline.scroll_seconds, 0.0);
    let mut output = ctx.run_ui(
        egui::RawInput {
            events: vec![event(false), egui::Event::PointerGone],
            ..Default::default()
        },
        |ui| {
            assert!(!ui.input(|input| input.pointer.primary_down()));
            // Explicitly test the adapter's missing-coordinate contract. egui may
            // still retain interact_pos during this release pass.
            super::super::continue_drag(ui, &mut app, &geo, None);
        },
    );
    output.textures_delta.clear();
    assert!(app.state.timeline.drag.is_none());
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.root_project(), &project);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn extreme_pointer_delta_keeps_the_last_representable_frame() {
    let (ctx, mut app, geo) = setup();
    app.state.timeline.snapping = false;
    let Some(Drag::RangeEdge(drag)) = app.state.timeline.drag.as_mut() else {
        panic!("expected range drag")
    };
    drag.endpoint = Endpoint::End;
    let original = app.state.timeline.range.unwrap();
    let mut output = ctx.run_ui(
        egui::RawInput {
            events: vec![egui::Event::PointerButton {
                pos: pos2(200.0, 24.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| super::super::continue_drag(ui, &mut app, &geo, Some(pos2(f32::MAX, 24.0))),
    );
    output.textures_delta.clear();
    assert_eq!(
        app.state.timeline.range,
        Some((original.0, app.frame_rate().snap_floor(Time::MAX)))
    );
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn missed_release_does_not_apply_a_later_hover() {
    let (ctx, mut app, geo) = setup();
    let range = app.state.timeline.range;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        assert!(!ui.input(|i| i.pointer.primary_down() || i.pointer.primary_released()));
        super::super::continue_drag(ui, &mut app, &geo, Some(pos2(350.0, 24.0)));
    });
    output.textures_delta.clear();
    assert_eq!(app.state.timeline.range, range);
    assert!(app.state.timeline.drag.is_none());
}
