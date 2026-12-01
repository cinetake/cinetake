use ct_model::Time;
use ct_model::annotation::{AnnotationKind, EffectKind};
use ct_model::cursor::{CursorRecord, CursorTrack, CursorWriter};
use ct_model::recording_drawing::{Drawing, DrawingEvent, DrawingTool, RecordingDrawings};

fn t(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}
fn drawing(tool: DrawingTool) -> Drawing {
    Drawing {
        points: Vec::new(),
        tool,
        from: [40.0, 60.0],
        to: [220.0, 130.0],
        color: [250, 40, 20, 255],
        width: 6.0,
        amount: if tool == DrawingTool::Pixelate {
            24.0
        } else {
            0.5
        },
    }
}
fn log(events: Vec<(f64, DrawingEvent)>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut writer = CursorWriter::new(&mut bytes, 640, 360).unwrap();
    writer
        .write(&CursorRecord::Move {
            t: t(0.0),
            x: 10.0,
            y: 20.0,
            image: 0,
            visible: true,
        })
        .unwrap();
    for (time, event) in events {
        writer
            .write(&CursorRecord::Drawing { t: t(time), event })
            .unwrap();
    }
    writer.flush().unwrap();
    bytes
}
#[test]
fn live_objects_keep_their_individual_lifetimes_without_changing_cursor_samples() {
    let first = drawing(DrawingTool::Arrow);
    let second = drawing(DrawingTool::Pixelate);
    let bytes = log(vec![
        (
            1.0,
            DrawingEvent::Add {
                id: 1,
                drawing: first.clone(),
            },
        ),
        (
            2.0,
            DrawingEvent::Add {
                id: 2,
                drawing: second.clone(),
            },
        ),
        (3.0, DrawingEvent::Hide { id: 1 }),
    ]);
    let recovered = RecordingDrawings::read(bytes.as_slice()).unwrap();
    assert_eq!(recovered.size, [640, 360]);
    assert_eq!(recovered.items.len(), 2);
    assert_eq!(
        (recovered.items[0].start, recovered.items[0].end),
        (t(1.0), Some(t(3.0)))
    );
    assert_eq!(
        (recovered.items[1].start, recovered.items[1].end),
        (t(2.0), None)
    );
    assert_eq!(recovered.items[0].drawing, first);
    assert_eq!(recovered.items[1].drawing, second);
    let cursor = CursorTrack::parse(bytes.as_slice());
    assert_eq!(cursor.samples.len(), 1);
    assert_eq!(cursor.samples[0].x, 10.0);
}
#[test]
fn clear_preserves_the_past_and_undo_removes_only_the_requested_object() {
    let bytes = log(vec![
        (
            1.0,
            DrawingEvent::Add {
                id: 1,
                drawing: drawing(DrawingTool::Rectangle),
            },
        ),
        (
            2.0,
            DrawingEvent::Add {
                id: 2,
                drawing: drawing(DrawingTool::Highlight),
            },
        ),
        (3.0, DrawingEvent::Clear),
        (
            4.0,
            DrawingEvent::Add {
                id: 3,
                drawing: drawing(DrawingTool::Pixelate),
            },
        ),
        (5.0, DrawingEvent::Remove { id: 2 }),
    ]);
    let recovered = RecordingDrawings::read(bytes.as_slice()).unwrap();
    assert_eq!(recovered.items.len(), 2);
    assert_eq!(recovered.items[0].drawing.tool, DrawingTool::Rectangle);
    assert_eq!(recovered.items[0].end, Some(t(3.0)));
    assert_eq!(recovered.items[1].drawing.tool, DrawingTool::Pixelate);
    assert_eq!(recovered.items[1].end, None);
}
#[test]
fn duplicate_ids_invalid_geometry_and_truncated_last_events_cannot_change_valid_objects() {
    let mut outside = drawing(DrawingTool::Pixelate);
    outside.to[0] = 99999.0;
    let mut bytes = log(vec![
        (
            1.0,
            DrawingEvent::Add {
                id: 1,
                drawing: drawing(DrawingTool::Arrow),
            },
        ),
        (
            1.5,
            DrawingEvent::Add {
                id: 1,
                drawing: drawing(DrawingTool::Pixelate),
            },
        ),
        (
            2.0,
            DrawingEvent::Add {
                id: 2,
                drawing: outside,
            },
        ),
        (-1.0, DrawingEvent::Clear),
    ]);
    let partial = serde_json::to_vec(&CursorRecord::Drawing {
        t: t(3.0),
        event: DrawingEvent::Clear,
    })
    .unwrap();
    bytes.extend(partial); // Complete JSON without the JSONL commit newline is still incomplete.
    let recovered = RecordingDrawings::read(bytes.as_slice()).unwrap();
    assert_eq!(recovered.items.len(), 1);
    assert_eq!(recovered.items[0].drawing.tool, DrawingTool::Arrow);
    assert_eq!(recovered.items[0].end, None);
}
#[test]
fn annotations_retain_direction_color_geometry_and_editable_effect_strength() {
    let mut arrow = drawing(DrawingTool::Arrow);
    arrow.from = [200.0, 100.0];
    arrow.to = [100.0, 200.0];
    let (a, center, rotation) = arrow.annotation();
    assert_eq!(center, [150.0, 150.0]);
    assert!((rotation - 135.0).abs() < 0.001);
    assert!((a.size[0] - 141.42136).abs() < 0.001);
    assert_eq!(a.style.stroke.unwrap().color, arrow.color);
    let mut pixels = drawing(DrawingTool::Pixelate);
    pixels.amount = 40.0;
    let (a, _, angle) = pixels.annotation();
    assert_eq!(angle, 0.0);
    assert!(
        matches!(a.kind, AnnotationKind::Effect(effect) if effect.kind==EffectKind::Pixelate && effect.amount==40.0)
    );
    assert_eq!(a.size, [180.0, 70.0]);
}
#[test]
fn old_cursor_logs_need_no_new_metadata() {
    let bytes = log(Vec::new());
    let recovered = RecordingDrawings::read(bytes.as_slice()).unwrap();
    assert!(recovered.items.is_empty());
}

#[test]
fn a_partial_log_write_cannot_acknowledge_a_later_mask_even_if_the_sink_recovers() {
    use std::io::{self, Write};
    use std::sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    };
    struct Sink {
        remaining: Arc<AtomicI32>,
        bytes: Vec<u8>,
    }
    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let remaining = self.remaining.load(Ordering::SeqCst);
            if remaining == 0 {
                return Err(io::Error::other("partial write"));
            }
            let count = if remaining > 0 {
                bytes.len().min(remaining as usize)
            } else {
                bytes.len()
            };
            self.bytes.extend_from_slice(&bytes[..count]);
            if remaining > 0 {
                self.remaining.fetch_sub(count as i32, Ordering::SeqCst);
            }
            Ok(count)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let remaining = Arc::new(AtomicI32::new(-1));
    let mut writer = CursorWriter::new(
        Sink {
            remaining: remaining.clone(),
            bytes: Vec::new(),
        },
        640,
        360,
    )
    .unwrap();
    remaining.store(12, Ordering::SeqCst);
    assert!(
        writer
            .write(&CursorRecord::Move {
                t: t(0.0),
                x: 0.0,
                y: 0.0,
                image: 0,
                visible: true
            })
            .is_err()
    );
    remaining.store(-1, Ordering::SeqCst);
    assert!(
        writer
            .write(&CursorRecord::Drawing {
                t: t(1.0),
                event: DrawingEvent::Add {
                    id: 1,
                    drawing: drawing(DrawingTool::Pixelate)
                }
            })
            .is_err()
    );
    assert!(writer.flush().is_err());
}
