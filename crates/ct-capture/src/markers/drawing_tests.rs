use super::*;
use ct_model::recording_drawing::{Drawing, DrawingEvent, DrawingTool, RecordingDrawings};

fn event() -> DrawingEvent {
    DrawingEvent::Add {
        id: 1,
        drawing: Drawing {
            points: Vec::new(),
            tool: DrawingTool::Pixelate,
            from: [10.0, 10.0],
            to: [100.0, 80.0],
            color: [255; 4],
            width: 5.0,
            amount: 20.0,
        },
    }
}
#[test]
fn drawing_commands_use_the_same_pause_and_stop_boundaries_as_recording() {
    let clock = RecordingClock::start();
    let writer = Arc::new(Mutex::new(
        CursorWriter::new(Vec::<u8>::new(), 640, 480).unwrap(),
    ));
    let commands = RecordingMarkers::new(clock.clone(), writer);
    let before = Instant::now();
    // Adjacent clock reads can share a counter tick. This fixture requires an
    // event strictly before the inclusive pause boundary, not an equal instant.
    while Instant::now() <= before {
        std::thread::yield_now();
    }
    clock.pause();
    assert!(
        commands.drawing_at(event(), before).unwrap().is_some(),
        "queued release before pause keeps its timestamp"
    );
    assert_eq!(commands.drawing_at(event(), Instant::now()).unwrap(), None);
    clock.resume();
    assert!(
        commands
            .drawing_at(DrawingEvent::Clear, Instant::now())
            .unwrap()
            .is_some()
    );
    clock.stop();
    assert_eq!(
        commands
            .drawing_at(DrawingEvent::Clear, Instant::now())
            .unwrap(),
        None
    );
}
#[derive(Clone, Default)]
struct Buffer {
    bytes: Arc<Mutex<Vec<u8>>>,
    flushes: Arc<std::sync::atomic::AtomicUsize>,
    fail: bool,
}
impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.fail {
            return Err(io::Error::other("disk full"));
        }
        self.flushes
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}
#[test]
fn a_completed_drawing_is_recoverable_before_the_writer_is_closed() {
    let buffer = Buffer::default();
    let writer = Arc::new(Mutex::new(
        CursorWriter::new(buffer.clone(), 640, 480).unwrap(),
    ));
    let commands = RecordingMarkers::new(RecordingClock::start(), writer);
    let time = commands
        .drawing_at(event(), Instant::now())
        .unwrap()
        .unwrap();
    assert_eq!(buffer.flushes.load(std::sync::atomic::Ordering::SeqCst), 1);
    let bytes = buffer.bytes.lock().unwrap().clone();
    let parsed = RecordingDrawings::read(bytes.as_slice()).unwrap();
    assert_eq!(parsed.items.len(), 1);
    assert_eq!(parsed.items[0].start, time);
    assert_eq!(parsed.items[0].end, None);
}
#[test]
fn drawing_flush_failures_reach_the_caller() {
    let writer = Arc::new(Mutex::new(
        CursorWriter::new(
            Buffer {
                fail: true,
                ..Default::default()
            },
            640,
            480,
        )
        .unwrap(),
    ));
    let commands = RecordingMarkers::new(RecordingClock::start(), writer);
    assert_eq!(
        commands
            .drawing_at(event(), Instant::now())
            .unwrap_err()
            .to_string(),
        "disk full"
    );
}

#[test]
fn interrupted_recording_recovery_copies_completed_drawing_events() {
    let mut original = Vec::new();
    let mut writer = CursorWriter::new(&mut original, 640, 480).unwrap();
    writer
        .write(&CursorRecord::Drawing {
            t: Time::from_seconds(0.5),
            event: event(),
        })
        .unwrap();
    writer
        .write(&CursorRecord::Drawing {
            t: Time::from_seconds(1.5),
            event: DrawingEvent::Clear,
        })
        .unwrap();
    writer.flush().unwrap();
    let mut interrupted = original.clone();
    interrupted.extend_from_slice(b"{\"kind\":\"drawing\"");
    let mut recovered = Vec::new();
    let result = crate::recovery::copy_cursor_prefix(
        interrupted.as_slice(),
        &mut recovered,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    assert!(result.truncated);
    assert_eq!(recovered, original);
    let log = RecordingDrawings::read(recovered.as_slice()).unwrap();
    assert_eq!(log.items.len(), 1);
    assert_eq!(log.items[0].end, Some(Time::from_seconds(1.5)));
}
