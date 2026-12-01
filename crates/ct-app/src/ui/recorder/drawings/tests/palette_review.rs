//! Additive device-free controls for the live recording command route.
use super::super::*;
use ct_capture::{RecordingClock, markers::RecordingMarkers};
use ct_model::cursor::{CursorRecord, CursorWriter};
use std::sync::{Arc, Mutex};

fn example() -> Drawing {
    Drawing {
        tool: DrawingTool::Rectangle,
        from: [9.0, 12.0],
        to: [100.0, 68.0],
        color: [23, 77, 122, 255],
        width: 8.0,
        amount: 0.5,
        points: Vec::new(),
    }
}

#[test]
fn palette_events_use_the_real_pause_clock_and_log_once_before_a_second_flush() {
    let clock = RecordingClock::start();
    let mut bytes = Vec::new();
    let writer = Arc::new(Mutex::new(CursorWriter::new(&mut bytes, 640, 480).unwrap()));
    let markers = RecordingMarkers::new(clock.clone(), writer);
    let mut controls = DrawingControls::default();
    let added = DrawingEvent::Add {
        id: 43,
        drawing: example(),
    };
    let start = Instant::now();
    controls.persist(added.clone(), start, |at, event| {
        markers.drawing_at(event, at)
    });
    let mut expected = vec![(clock.at(start).unwrap(), added)];
    assert_eq!(controls.history, [43]);

    // An actor may already have paused after the UI sampled Recording. Its
    // clock rejects the operation and the actual controls must retain the ink.
    clock.pause();
    let mut skipped = false;
    controls.apply_from_palette(DrawingCommand::HideAll, false, |at, event| {
        let accepted = markers.drawing_at(event, at)?;
        assert_eq!(accepted, None);
        skipped = true;
        Ok(accepted)
    });
    assert!(skipped && controls.objects.len() == 1);
    clock.resume();

    for (command, wanted) in [
        (DrawingCommand::HideAll, DrawingEvent::Clear),
        (DrawingCommand::UndoLast, DrawingEvent::Remove { id: 43 }),
    ] {
        let earliest = Instant::now();
        let mut acknowledged = None;
        controls.apply_from_palette(command, false, |at, event| {
            assert!(
                (earliest..=Instant::now()).contains(&at),
                "stamp this submission"
            );
            assert_eq!(event, wanted);
            let accepted = markers.drawing_at(event, at)?;
            let exact = clock.at(at).expect("active source-clock interval");
            assert_eq!(accepted, Some(exact));
            assert!(
                acknowledged.replace(exact).is_none(),
                "exactly one submission"
            );
            Ok(accepted)
        });
        expected.push((
            acknowledged.expect("published in the selection pass"),
            wanted,
        ));
        controls
            .flush_with(|_, _| panic!("the next bar flush must not write the same event twice"));
    }
    assert!(controls.objects.is_empty() && controls.history.is_empty());
    drop(markers);
    let mut records = serde_json::Deserializer::from_slice(&bytes).into_iter::<CursorRecord>();
    assert!(matches!(
        records.next().unwrap().unwrap(),
        CursorRecord::Header {
            width: 640,
            height: 480,
            ..
        }
    ));
    let draws: Vec<_> = records
        .map(|record| match record.unwrap() {
            CursorRecord::Drawing { t, event } => (t, event),
            other => panic!("unexpected cursor record: {other:?}"),
        })
        .collect();
    assert_eq!(draws, expected);
}

#[test]
fn palette_failure_paints_the_localized_toolbar_warning_and_keeps_custom_style() {
    let mut controls = DrawingControls {
        color: 3,
        width: 11.0,
        block: 37.0,
        ..Default::default()
    };
    controls.apply_from_palette(
        DrawingCommand::Mode(Some(DrawingTool::Pen)),
        false,
        |_, _| panic!("mode selection wrote ink"),
    );
    assert_eq!(controls.tool, Some(DrawingTool::Pen));
    assert_eq!(
        (controls.color, controls.width, controls.block),
        (3, 11.0, 37.0)
    );
    controls.persist(
        DrawingEvent::Add {
            id: 8,
            drawing: example(),
        },
        Instant::now(),
        |_, _| Ok(Some(Time::ZERO)),
    );
    controls.close_tools(); // The recorder closes its toolbox while the local search is open.
    controls.apply_from_palette(DrawingCommand::HideAll, false, |_, _| {
        Err(std::io::Error::other("synthetic sink refused clear"))
    });
    assert_eq!(controls.history, [8]);
    assert_eq!(controls.objects.len(), 1);
    assert_eq!(controls.tool, None);
    assert_eq!(
        (controls.color, controls.width, controls.block),
        (3, 11.0, 37.0)
    );

    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(700.0, 330.0))
        .build_ui_state(
            |ui, controls: &mut DrawingControls| {
                if controls.open {
                    controls.show(ui, false);
                }
            },
            controls,
        );
    h.run();
    let warning = ct_i18n::tr("recorder-draw-failed");
    assert!(h.output().shapes.iter().any(|s| {
        matches!(&s.shape, egui::Shape::Text(text) if text.galley.job.text == warning && s.clip_rect.intersects(text.visual_bounding_rect()))
    }), "the localized failed-write message must be painted in the open toolbar");
}
