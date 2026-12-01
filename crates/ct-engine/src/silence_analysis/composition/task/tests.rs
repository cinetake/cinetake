use super::*;
use crossbeam_channel::{Receiver, bounded};
use std::time::{Duration, Instant};

fn recv<T>(receiver: &Receiver<T>) -> T {
    receiver
        .recv_timeout(Duration::from_secs(10))
        .expect("task handshake")
}
fn report() -> Report {
    Report {
        candidates: Vec::new(),
        source_files: Vec::new(),
        rendered_frames: 1,
        end: ct_model::Time(1),
    }
}
struct Owner(crossbeam_channel::Sender<std::thread::ThreadId>);
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.0.send(std::thread::current().id());
    }
}

#[test]
fn cancel_revokes_immediately_but_retirement_waits_for_the_actual_owned_analyzer() {
    let (entered, entries) = bounded(1);
    let (release, releases) = bounded(1);
    let (drop, drops) = bounded(1);
    let (notice, notices) = bounded(1);
    let task = Task::start_using(
        super::super::tests::request(),
        Arc::new(move || {
            let _ = notice.send(());
        }),
        move |_, cancel| {
            let _owner = Owner(drop);
            entered.send(()).unwrap();
            recv(&releases);
            assert!(cancel());
            Ok(report())
        },
    )
    .unwrap();
    recv(&entries);
    assert!(matches!(task.status(), Status::Pending));
    task.cancel();
    assert!(matches!(task.status(), Status::Cancelled));
    assert!(!task.is_finished());
    assert!(drops.is_empty());
    release.send(()).unwrap();
    assert_ne!(recv(&drops), std::thread::current().id());
    recv(&notices);
    let end = Instant::now() + Duration::from_secs(10);
    while !task.is_finished() {
        assert!(Instant::now() < end);
        std::thread::yield_now();
    }
    assert!(matches!(task.status(), Status::Cancelled));
}

#[test]
fn dropping_a_held_task_detaches_and_panics_never_publish_a_ready_report() {
    let (entered, entries) = bounded(1);
    let (release, releases) = bounded(1);
    let (drop, drops) = bounded(1);
    let (notice, notices) = bounded(1);
    let task = Task::start_using(
        super::super::tests::request(),
        Arc::new(move || {
            let _ = notice.send(());
        }),
        move |_, cancel| {
            let _owner = Owner(drop);
            entered.send(()).unwrap();
            recv(&releases);
            assert!(cancel());
            Ok(report())
        },
    )
    .unwrap();
    recv(&entries);
    let (done, retired) = bounded(1);
    let dropper = std::thread::spawn(move || {
        std::mem::drop(task);
        done.send(()).unwrap();
    });
    recv(&retired);
    dropper.join().unwrap();
    assert!(drops.is_empty());
    release.send(()).unwrap();
    recv(&drops);
    recv(&notices);
    let (notice, notices) = bounded(1);
    let task = Task::start_using(
        super::super::tests::request(),
        Arc::new(move || {
            let _ = notice.send(());
            panic!("notification panic");
        }),
        |_, _| panic!("analyzer panic"),
    )
    .unwrap();
    recv(&notices);
    assert!(matches!(task.status(),Status::Failed(error) if matches!(*error,Error::Worker)));
}
