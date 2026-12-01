//! Cursor recovery shares the unchanged R13 log and its terminal I/O failure.
use super::*;
use ct_model::cursor::{Click, KeyPress, MouseButton};
use ct_model::recording_drawing::{
    Drawing, DrawingEvent, DrawingTool, RecordingDrawings, TimedDrawing,
};
use std::cell::RefCell;
use std::rc::Rc;

fn drawing() -> Drawing {
    Drawing {
        points: Vec::new(),
        tool: DrawingTool::Pixelate,
        from: [10.0, 15.0],
        to: [100.0, 80.0],
        color: [200, 40, 60, 255],
        width: 4.0,
        amount: 16.0,
    }
}

fn add_drawing(t: Time) -> CursorRecord {
    CursorRecord::Drawing {
        t,
        event: DrawingEvent::Add {
            id: 1,
            drawing: drawing(),
        },
    }
}

#[test]
fn unresolved_cursor_preserves_interleaved_drawing_key_and_click_records() {
    let mut state = CursorSamples::default();
    let mut bytes = Vec::new();
    let now = Instant::now();
    {
        let mut writer = CursorWriter::new(&mut bytes, 320, 200).unwrap();
        state
            .record(&mut writer, ([12, 18], 7, true), now, || at(0), |_| None)
            .unwrap();
        writer.write(&add_drawing(at(10))).unwrap();
        writer.flush().unwrap();
        writer
            .write(&CursorRecord::Key {
                t: at(20),
                keys: "Ctrl+Alt+K".into(),
            })
            .unwrap();
        for (time, down) in [(30, true), (40, false)] {
            writer
                .write(&CursorRecord::Click {
                    t: at(time),
                    x: 12.0,
                    y: 18.0,
                    button: MouseButton::Right,
                    down,
                })
                .unwrap();
        }
        writer
            .write(&CursorRecord::Drawing {
                t: at(90),
                event: DrawingEvent::Hide { id: 1 },
            })
            .unwrap();
        writer.flush().unwrap();
        state
            .record(
                &mut writer,
                ([12, 18], 7, true),
                now + Duration::from_millis(100),
                || at(100),
                |_| Some(shape(190)),
            )
            .unwrap();
        writer.flush().unwrap();
    }
    let cursor = parsed(&bytes);
    assert_eq!(cursor.size, [320, 200]);
    assert_eq!(cursor.images.len(), 1);
    assert_eq!(cursor.images.get(&1), Some(&shape(190)));
    assert_eq!(
        cursor.samples,
        vec![
            CursorSample {
                t: at(0),
                x: 12.0,
                y: 18.0,
                image: 0,
                visible: true
            },
            CursorSample {
                t: at(100),
                x: 12.0,
                y: 18.0,
                image: 1,
                visible: true
            },
        ]
    );
    assert_eq!(
        cursor.keys,
        vec![KeyPress {
            t: at(20),
            keys: "Ctrl+Alt+K".into()
        }]
    );
    assert_eq!(
        cursor.clicks,
        vec![
            Click {
                t: at(30),
                x: 12.0,
                y: 18.0,
                button: MouseButton::Right,
                down: true
            },
            Click {
                t: at(40),
                x: 12.0,
                y: 18.0,
                button: MouseButton::Right,
                down: false
            },
        ]
    );
    assert_eq!(
        RecordingDrawings::read(bytes.as_slice()).unwrap(),
        RecordingDrawings {
            size: [320, 200],
            items: vec![TimedDrawing {
                start: at(10),
                end: Some(at(90)),
                drawing: drawing()
            }],
        }
    );
    assert_eq!(bytes.iter().filter(|&&byte| byte == b'\n').count(), 9);
}

#[derive(Clone, Default)]
struct PartialOutput {
    bytes: Rc<RefCell<Vec<u8>>>,
    remaining: Rc<Cell<Option<usize>>>,
}

impl Write for PartialOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = match self.remaining.get() {
            Some(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "owned partial cursor image",
                ));
            }
            Some(left) => {
                let count = left.min(bytes.len());
                self.remaining.set(Some(left - count));
                count
            }
            None => bytes.len(),
        };
        self.bytes.borrow_mut().extend_from_slice(&bytes[..count]);
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn exact_failure(result: io::Result<()>) {
    let error = result.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(error.to_string(), "owned partial cursor image");
}

#[test]
fn partial_cursor_image_cannot_acknowledge_later_drawing_or_input_when_sink_recovers() {
    let output = PartialOutput::default();
    let mut writer = CursorWriter::new(output.clone(), 320, 200).unwrap();
    writer.write(&add_drawing(at(5))).unwrap();
    writer.flush().unwrap();
    let committed = output.bytes.borrow().len();
    output.remaining.set(Some(13));
    let mut state = CursorSamples::default();
    let now = Instant::now();
    exact_failure(state.record(
        &mut writer,
        ([12, 18], 7, true),
        now,
        || panic!("incomplete image must fail before sampling time"),
        |_| Some(shape(190)),
    ));
    assert!(state.images.is_empty());
    assert!(state.last.is_none());
    let failed = output.bytes.borrow().clone();
    assert_eq!(
        failed.len(),
        committed + 13,
        "the actual image write must be partial"
    );
    assert_ne!(failed.last(), Some(&b'\n'));
    output.remaining.set(None);
    for record in [
        CursorRecord::Drawing {
            t: at(20),
            event: DrawingEvent::Clear,
        },
        CursorRecord::Key {
            t: at(30),
            keys: "Ctrl+K".into(),
        },
        CursorRecord::Click {
            t: at(40),
            x: 12.0,
            y: 18.0,
            button: MouseButton::Right,
            down: true,
        },
    ] {
        exact_failure(writer.write(&record));
    }
    exact_failure(state.record(
        &mut writer,
        ([12, 18], 7, true),
        now + Duration::from_millis(100),
        || panic!("sticky writer must reject later movement"),
        |_| Some(shape(190)),
    ));
    exact_failure(writer.flush());
    assert_eq!(
        *output.bytes.borrow(),
        failed,
        "no bytes after the first failure"
    );
    assert!(state.images.is_empty());
    assert!(state.last.is_none());
    let cursor = parsed(&failed);
    assert!(cursor.images.is_empty() && cursor.samples.is_empty());
    assert!(cursor.keys.is_empty() && cursor.clicks.is_empty());
    assert_eq!(
        RecordingDrawings::read(failed.as_slice()).unwrap(),
        RecordingDrawings {
            size: [320, 200],
            items: vec![TimedDrawing {
                start: at(5),
                end: None,
                drawing: drawing()
            }],
        }
    );
}
