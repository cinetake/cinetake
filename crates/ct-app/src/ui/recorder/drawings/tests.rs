use super::*;

#[test]
fn felt_tip_button_records_turns_and_times_in_one_editable_object() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut state = DrawingControls::default();
    state.toggle();
    let mut h = Harness::builder()
        .with_size(egui::vec2(520.0, 300.0))
        .build_ui_state(|ui, s: &mut DrawingControls| s.show(ui, false), state);
    h.run();
    h.get_by_label(&ct_i18n::tr("recorder-draw-pen")).click();
    h.run();
    assert_eq!(h.state().tool, Some(DrawingTool::Pen));
    let at = Instant::now();
    for (index, (kind, position)) in [
        (PointerKind::Down, [20.0, 20.0]),
        (PointerKind::Move, [100.0, 20.0]),
        (PointerKind::Move, [100.0, 100.0]),
        (PointerKind::Up, [20.0, 20.0]),
    ]
    .into_iter()
    .enumerate()
    {
        h.state_mut().pointer(
            PointerEvent {
                kind,
                position,
                at: at + Duration::from_millis(index as u64 * 100),
            },
            [640, 360],
            false,
            |_, event| {
                assert!(matches!(event, DrawingEvent::Add { .. }));
                Ok(Some(Time::from_seconds(1.0)))
            },
        );
    }
    let state = h.state();
    assert_eq!(state.objects.len(), 1);
    assert_eq!(state.history.len(), 1);
    let d = &state.objects[0].1;
    assert_eq!(
        d.points.iter().map(|p| p.position).collect::<Vec<_>>(),
        vec![[20.0, 20.0], [100.0, 20.0], [100.0, 100.0], [20.0, 20.0]]
    );
    assert_eq!(d.duration(), Time::from_millis(300));
    assert!(d.valid([640, 360]));
}
#[test]
fn freehand_pause_and_escape_do_not_commit_partial_paths() {
    for paused in [false, true] {
        let mut state = DrawingControls::default();
        state.toggle();
        state.tool = Some(DrawingTool::Pen);
        state.pointer(
            pointer(PointerKind::Down, 20.0, 20.0),
            [640, 360],
            false,
            |_, _| panic!(),
        );
        state.pointer(
            pointer(PointerKind::Move, 80.0, 90.0),
            [640, 360],
            false,
            |_, _| panic!(),
        );
        if !paused {
            state.pointer(
                pointer(PointerKind::Escape, 0.0, 0.0),
                [640, 360],
                false,
                |_, _| panic!(),
            );
        }
        state.pointer(
            pointer(PointerKind::Up, 100.0, 30.0),
            [640, 360],
            paused,
            |_, _| panic!("cancelled path was persisted"),
        );
        assert!(state.draft.is_none() && state.objects.is_empty());
    }
}
#[test]
fn freehand_limit_reports_failure_without_persisting_a_truncated_stroke() {
    let mut state = DrawingControls::default();
    state.toggle();
    state.tool = Some(DrawingTool::Pen);
    state.pointer(
        pointer(PointerKind::Down, 10.0, 10.0),
        [640, 360],
        false,
        |_, _| panic!(),
    );
    let points = &mut state.draft.as_mut().unwrap().drawing.points;
    points.resize(ct_model::annotation::MAX_FREEHAND_POINTS, points[0]);
    state.pointer(
        pointer(PointerKind::Move, 50.0, 50.0),
        [640, 360],
        false,
        |_, _| panic!(),
    );
    state.pointer(
        pointer(PointerKind::Up, 100.0, 50.0),
        [640, 360],
        false,
        |_, _| panic!("truncated stroke was persisted"),
    );
    assert!(state.draft.is_none() && state.objects.is_empty());
    assert_eq!(state.error, Some(ct_i18n::tr("recorder-draw-too-long")));
}

fn pointer(kind: PointerKind, x: f32, y: f32) -> PointerEvent {
    PointerEvent {
        kind,
        position: [x, y],
        at: Instant::now(),
    }
}
#[test]
fn a_drag_only_commits_on_release_and_failed_saves_do_not_confirm_an_object() {
    let mut state = DrawingControls::default();
    state.toggle();
    state.tool = Some(DrawingTool::Pixelate);
    state.pointer(
        pointer(PointerKind::Down, 10.0, 20.0),
        [640, 480],
        false,
        |_, _| panic!("draft is not a saved object"),
    );
    state.pointer(
        pointer(PointerKind::Move, 100.0, 120.0),
        [640, 480],
        false,
        |_, _| panic!("draft is not a saved object"),
    );
    assert!(state.objects.is_empty());
    state.pointer(
        pointer(PointerKind::Up, 100.0, 120.0),
        [640, 480],
        false,
        |_, _| Err(std::io::Error::other("disk full")),
    );
    assert!(state.objects.is_empty());
    assert!(state.error.as_ref().unwrap().contains("disk full"));
    state.pointer(
        pointer(PointerKind::Down, 10.0, 20.0),
        [640, 480],
        false,
        |_, _| unreachable!(),
    );
    let released = pointer(PointerKind::Up, 110.0, 130.0);
    state.pointer(released, [640,480], false, |at,event| {
        assert_eq!(at,released.at);
        assert!(matches!(event,DrawingEvent::Add { drawing, .. } if drawing.tool==DrawingTool::Pixelate && drawing.to==[110.0,130.0]));
        Ok(Some(Time::from_seconds(1.0)))
    });
    assert_eq!(state.objects.len(), 1);
    assert_eq!(state.history.len(), 1);
}
#[test]
fn pause_and_escape_cancel_the_draft_and_do_not_erase_earlier_drawings() {
    let mut state = DrawingControls::default();
    state.toggle();
    state.pointer(
        pointer(PointerKind::Down, 10.0, 20.0),
        [640, 480],
        false,
        |_, _| unreachable!(),
    );
    state.pointer(
        pointer(PointerKind::Up, 100.0, 120.0),
        [640, 480],
        true,
        |_, _| panic!("paused drawing"),
    );
    assert!(state.draft.is_none() && state.objects.is_empty());
    state.pointer(
        pointer(PointerKind::Down, 10.0, 20.0),
        [640, 480],
        false,
        |_, _| unreachable!(),
    );
    state.pointer(
        pointer(PointerKind::Escape, 0.0, 0.0),
        [640, 480],
        false,
        |_, _| unreachable!(),
    );
    state.pointer(
        pointer(PointerKind::Up, 100.0, 120.0),
        [640, 480],
        false,
        |_, _| panic!("escaped drawing"),
    );
    assert!(state.tool.is_none() && state.objects.is_empty());
}
#[test]
fn clear_and_undo_change_the_live_state_only_after_the_log_acknowledges_them() {
    let mut state = DrawingControls::default();
    let drawing = Drawing {
        points: Vec::new(),
        tool: DrawingTool::Rectangle,
        from: [10.0, 10.0],
        to: [100.0, 100.0],
        color: [255, 0, 0, 255],
        width: 5.0,
        amount: 0.5,
    };
    state.persist(
        DrawingEvent::Add { id: 1, drawing },
        Instant::now(),
        |_, _| Ok(Some(Time::ZERO)),
    );
    state.persist(DrawingEvent::Clear, Instant::now(), |_, _| {
        Err(std::io::Error::other("disk full"))
    });
    assert_eq!(state.objects.len(), 1);
    state.persist(DrawingEvent::Clear, Instant::now(), |_, _| {
        Ok(Some(Time::from_seconds(1.0)))
    });
    assert!(state.objects.is_empty());
    assert_eq!(state.history, vec![1]);
    state.persist(DrawingEvent::Remove { id: 1 }, Instant::now(), |_, _| {
        Ok(Some(Time::from_seconds(2.0)))
    });
    assert!(state.history.is_empty());
}
#[test]
fn pixelation_preview_changes_only_the_requested_region_and_never_the_capture_buffer() {
    let size = [64, 48];
    let frame: Vec<_> = (0..size[1])
        .flat_map(|y| (0..size[0]).flat_map(move |x| [(x * 3) as u8, (y * 4) as u8, 100, 255]))
        .collect();
    let original = frame.clone();
    let drawing = Drawing {
        points: Vec::new(),
        tool: DrawingTool::Pixelate,
        from: [16.0, 16.0],
        to: [48.0, 40.0],
        color: [255; 4],
        width: 5.0,
        amount: 8.0,
    };
    let mut renderer = render::Renderer::default();
    let output = renderer
        .render(size, size, &frame, &[drawing], None)
        .unwrap();
    assert_eq!(frame, original);
    let pixel = |x: usize, y: usize| &output[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
    assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
    assert_eq!(pixel(16, 16), pixel(23, 23));
    assert_ne!(pixel(16, 16), pixel(24, 24));
    assert_eq!(pixel(48, 40), [0, 0, 0, 0]);
    assert!(
        renderer
            .render(size, size, &frame, &[], None)
            .unwrap()
            .iter()
            .all(|b| *b == 0)
    );
}
mod palette;

mod palette_review;
