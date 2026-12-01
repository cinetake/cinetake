//! Pause-aware recording markers written into the existing incremental input log.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ct_model::Time;
use ct_model::cursor::{CursorRecord, CursorWriter};

use crate::RecordingClock;

/// The pointer logger and marker commands serialize their complete JSONL records.
pub type SharedCursorWriter<W> = Arc<Mutex<CursorWriter<W>>>;

pub struct RecordingMarkers<W: Write> {
    clock: RecordingClock,
    writer: SharedCursorWriter<W>,
}

impl<W: Write> RecordingMarkers<W> {
    /// Writes a completed drawing command before the UI confirms it. Native
    /// pointer releases keep their original timestamp across queued UI frames.
    pub fn drawing_at(
        &self,
        event: ct_model::recording_drawing::DrawingEvent,
        at: Instant,
    ) -> io::Result<Option<Time>> {
        if !event.valid([16384; 2]) || at > Instant::now() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid drawing command",
            ));
        }
        let Some(t) = self.clock.at(at) else {
            return Ok(None);
        };
        if matches!(&event, ct_model::recording_drawing::DrawingEvent::Add {drawing,..} if drawing.duration() > t)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "stroke starts before the recording",
            ));
        }
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| io::Error::other("the recording log writer stopped"))?;
        writer.write(&CursorRecord::Drawing { t, event })?;
        writer.flush()?;
        Ok(Some(t))
    }

    pub fn new(clock: RecordingClock, writer: SharedCursorWriter<W>) -> Self {
        Self { clock, writer }
    }

    /// Persists a point before returning, so an immediate stop cannot lose a queued
    /// command. A paused recording has no advancing source clock and ignores marks.
    /// The label is supplied by the caller; an empty label is valid metadata.
    pub fn add(&self, label: impl Into<String>) -> io::Result<Option<Time>> {
        let Some(t) = self.clock.at(Instant::now()) else {
            return Ok(None);
        };
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| io::Error::other("the recording log writer stopped"))?;
        writer.write(&CursorRecord::Marker {
            t,
            label: label.into(),
        })?;
        writer.flush()?;
        Ok(Some(t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::cursor::CursorTrack;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone, Default)]
    struct Sink {
        bytes: Arc<Mutex<Vec<u8>>>,
        flushes: Arc<AtomicUsize>,
        fail_flush: bool,
    }

    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            if self.fail_flush {
                return Err(io::Error::other("disk full"));
            }
            self.flushes.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }

    fn setup(
        sink: Sink,
    ) -> (
        RecordingClock,
        SharedCursorWriter<Sink>,
        RecordingMarkers<Sink>,
    ) {
        let clock = RecordingClock::start();
        let writer = Arc::new(Mutex::new(CursorWriter::new(sink, 640, 480).unwrap()));
        let markers = RecordingMarkers::new(clock.clone(), writer.clone());
        (clock, writer, markers)
    }

    #[test]
    fn marker_commands_use_the_capture_clock_and_flush_before_returning() {
        let sink = Sink::default();
        let (clock, writer, markers) = setup(sink.clone());
        writer
            .lock()
            .unwrap()
            .write(&CursorRecord::Move {
                t: Time::ZERO,
                x: 5.0,
                y: 8.0,
                image: 0,
                visible: true,
            })
            .unwrap();
        let before = clock.now();
        let first = markers.add("Grüße Привет").unwrap().unwrap();
        assert!((before..=clock.now()).contains(&first));
        let second = markers.add("").unwrap().unwrap();
        assert!(second >= first);
        assert_eq!(sink.flushes.load(Ordering::Relaxed), 2);
        let bytes = sink.bytes.lock().unwrap().clone();
        let parsed = CursorTrack::parse(bytes.as_slice());
        assert_eq!(parsed.samples.len(), 1);
        assert_eq!(parsed.markers.len(), 2);
        assert_eq!(parsed.markers[0].t, first);
        assert_eq!(parsed.markers[0].label, "Grüße Привет");
        assert_eq!(parsed.markers[1].label, "");
    }

    #[test]
    fn paused_commands_do_not_write_and_resumed_commands_share_the_same_origin() {
        let sink = Sink::default();
        let (clock, _, markers) = setup(sink.clone());
        clock.pause();
        let bytes = sink.bytes.lock().unwrap().clone();
        assert_eq!(markers.add("Ignored").unwrap(), None);
        assert_eq!(*sink.bytes.lock().unwrap(), bytes);
        assert_eq!(sink.flushes.load(Ordering::Relaxed), 0);
        let paused = clock.now();
        clock.resume();
        let recorded = markers.add("Resumed").unwrap().unwrap();
        assert!((paused..=clock.now()).contains(&recorded));
        assert_eq!(sink.flushes.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn marker_flush_failures_are_returned_to_the_command_caller() {
        let (_, _, markers) = setup(Sink {
            fail_flush: true,
            ..Default::default()
        });
        assert_eq!(
            markers.add("Unconfirmed").unwrap_err().to_string(),
            "disk full"
        );
    }

    #[test]
    fn a_marker_is_readable_from_disk_before_the_buffered_writer_is_dropped() {
        use std::fs::OpenOptions;
        use std::io::BufWriter;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(format!("recording-marker-{stamp}.ctcursor"));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        let writer = Arc::new(Mutex::new(
            CursorWriter::new(BufWriter::new(file), 640, 480).unwrap(),
        ));
        let markers = RecordingMarkers::new(RecordingClock::start(), writer.clone());
        let time = markers.add("Already saved").unwrap().unwrap();
        let recovered = CursorTrack::load_markers(&path).unwrap();
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].t, time);
        assert_eq!(recovered[0].label, "Already saved");
        drop(markers);
        drop(writer);
        std::fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
#[path = "markers/drawing_tests.rs"]
mod drawing_tests;
