mod audio_summary;

use super::*;
use crate::diagnostic_log::{TARGET, format::StageLine};
use std::sync::{Mutex, atomic::AtomicBool};

const EVENT: &str = "pid=1 operation=2 kind=stop stage=encoder_join phase=begin elapsed_ms=3";

fn line() -> StageLine {
    StageLine::from_record(
        &log::Record::builder()
            .level(log::Level::Info)
            .target(TARGET)
            .args(format_args!("{EVENT}"))
            .build(),
    )
    .unwrap()
}

fn spawn(work: Box<dyn FnOnce() + Send>) -> io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().spawn(work)
}

#[derive(Clone)]
struct Buffer(Arc<Mutex<Vec<u8>>>);
impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn whole_record_cap_includes_header_loss_and_footer() {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let (sink, guard) = start(Buffer(bytes.clone()), 1024, 128, spawn).unwrap();
    for _ in 0..100 {
        sink.offer(line());
    }
    let Drain::Complete(report) = guard.finish() else {
        panic!("writer did not complete")
    };
    assert_eq!(report.reason, Reason::ByteLimit);
    assert!(report.lost > 0);
    let bytes = bytes.lock().unwrap();
    assert_eq!(bytes.len(), report.bytes);
    assert!(bytes.len() <= 1024);
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.ends_with("diagnostic status=byte_limit\n"));
    assert!(text.contains("diagnostic status=loss dropped="));
    assert!(text.lines().filter(|line| line.starts_with("pid=")).count() > 0);
    assert!(
        text.lines()
            .filter(|line| line.starts_with("pid="))
            .all(|line| line == EVENT)
    );
    assert_eq!(BYTE_LIMIT, 1024 * 1024);
}

struct Blocked {
    buffer: Buffer,
    entered: Option<Sender<()>>,
    release: Receiver<()>,
}
impl Write for Blocked {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(entered) = self.entered.take() {
            let _ = entered.send(());
            self.release.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        self.buffer.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn full_queue_never_waits_for_a_blocked_file_and_reports_loss_after_release() {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let (entered, observed) = bounded(1);
    let (release, released) = bounded(1);
    let writer = Blocked {
        buffer: Buffer(bytes.clone()),
        entered: Some(entered),
        release: released,
    };
    let (sink, guard) = start(writer, BYTE_LIMIT, 2, spawn).unwrap();
    let entered = observed.recv_timeout(Duration::from_secs(2));
    let (offered, offers_done) = bounded(1);
    let producer = std::thread::spawn(move || {
        for _ in 0..20 {
            sink.offer(line());
        }
        let _ = offered.send(());
        sink
    });
    let completed_while_blocked = offers_done.recv_timeout(Duration::from_secs(1));
    // Always release native-like I/O before assertions or joining the fixture.
    let _ = release.send(());
    let sink = producer.join().unwrap();
    let result = guard.finish();
    assert!(entered.is_ok());
    assert!(
        completed_while_blocked.is_ok(),
        "producer waited for blocked diagnostic I/O"
    );
    let Drain::Complete(report) = result else {
        panic!("writer did not drain")
    };
    assert_eq!(report.reason, Reason::Closed);
    assert_eq!(report.lost, 18);
    let bytes = bytes.lock().unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert_eq!(text.lines().filter(|line| *line == EVENT).count(), 2);
    assert!(text.contains("diagnostic status=loss dropped=18\n"));
    drop(sink);
}

#[test]
fn exit_deadline_never_joins_a_blocked_writer() {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let (entered, observed) = bounded(1);
    let (release, released) = bounded(1);
    let writer = Blocked {
        buffer: Buffer(bytes),
        entered: Some(entered),
        release: released,
    };
    let (sink, guard) = start(writer, BYTE_LIMIT, 2, spawn).unwrap();
    let completed = guard.done.clone();
    let entered = observed.recv_timeout(Duration::from_secs(2));
    let (finished, result) = bounded(1);
    let finishing = std::thread::spawn(move || {
        let _ = finished.send(guard.finish_with_timeout(Duration::from_millis(30)));
    });
    let before_release = result.recv_timeout(Duration::from_secs(1));
    let _ = release.send(());
    finishing.join().unwrap();
    let eventually = completed.recv_timeout(Duration::from_secs(2));
    assert!(entered.is_ok());
    assert_eq!(before_release.unwrap(), Drain::TimedOut);
    assert_eq!(eventually.unwrap().reason, Reason::Closed);
    drop(sink);
}

#[test]
fn failure_is_explicit_even_when_the_file_cannot_accept_a_status_marker() {
    struct Fails;
    impl Write for Fails {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("private path detail"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let (sink, guard) = start(Fails, BYTE_LIMIT, 2, spawn).unwrap();
    sink.offer(line());
    let Drain::Complete(report) = guard.finish() else {
        panic!("failure report missing")
    };
    assert_eq!(report.reason, Reason::WriteError);
    assert_eq!(report.bytes, 0);
    drop(sink);
}

#[test]
fn failed_worker_spawn_closes_only_its_owned_writer() {
    struct Owned(Arc<AtomicBool>);
    impl Write for Owned {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            panic!("rejected worker ran")
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Drop for Owned {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let dropped = Arc::new(AtomicBool::new(false));
    let result = start(Owned(dropped.clone()), BYTE_LIMIT, 2, |_work| {
        Err(io::Error::other("injected spawn failure"))
    });
    assert!(result.is_err());
    assert!(dropped.load(Ordering::SeqCst));
}

#[test]
fn guard_drop_closes_acceptance_even_while_global_logger_would_retain_sender() {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let (sink, guard) = start(Buffer(bytes.clone()), BYTE_LIMIT, 2, spawn).unwrap();
    let completed = guard.done.clone();
    sink.offer(line());
    drop(guard);
    let report = completed.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(report.reason, Reason::Closed);
    sink.offer(line());
    let text = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
    assert_eq!(text.lines().filter(|line| *line == EVENT).count(), 1);
    assert!(text.ends_with("diagnostic status=closed\n"));
    drop(sink);
}
