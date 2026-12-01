//! Device-free controls: generated streams record when they are built, started
//! and closed; no audio endpoint is opened.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn push(&self, event: String) {
        self.0.lock().unwrap().push(event);
    }

    fn events(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }

    fn wait_for(&self, event: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.events().iter().any(|e| e == event) {
            assert!(
                Instant::now() < deadline,
                "{event} never happened: {:?}",
                self.events()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

struct Generated {
    id: u64,
    log: Log,
}

impl Capture for Generated {
    fn play(&self) -> Result<(), AudioCaptureError> {
        self.log.push(format!("play {}", self.id));
        Ok(())
    }
}

impl Drop for Generated {
    fn drop(&mut self) {
        self.log.push(format!("close {}", self.id));
    }
}

/// A follower whose `open` fails from build number `fail_from` on.
fn follower(health: &AudioHealth, fail_from: u64) -> (Follower, Log, Arc<Mutex<Vec<Rerouter>>>) {
    let log = Log::default();
    let rerouters = Arc::new(Mutex::new(Vec::new()));
    let (open_log, open_rerouters) = (log.clone(), rerouters.clone());
    let mut built = 0;
    let follower = Follower::start(health.clone(), move |rerouter| {
        let id = built;
        built += 1;
        if id >= fail_from {
            open_log.push(format!("refuse {id}"));
            return Err(AudioCaptureError::NotFound("new default".into()));
        }
        open_log.push(format!("build {id}"));
        open_rerouters.lock().unwrap().push(rerouter);
        Ok(Generated {
            id,
            log: open_log.clone(),
        })
    })
    .unwrap();
    (follower, log, rerouters)
}

fn rerouter(rerouters: &Arc<Mutex<Vec<Rerouter>>>, index: usize) -> Rerouter {
    rerouters.lock().unwrap()[index].clone()
}

#[test]
fn a_default_switch_replaces_the_stream_without_failing_the_source() {
    let health = AudioHealth::default();
    let (follower, log, rerouters) = follower(&health, u64::MAX);
    assert_eq!(log.events(), ["build 0", "play 0"]);
    assert!(rerouter(&rerouters, 0).request());
    log.wait_for("play 1");
    // The replacement is built before the former endpoint closes, and it only
    // starts sending after that close: blocks of two devices never interleave.
    assert_eq!(
        log.events(),
        ["build 0", "play 0", "build 1", "close 0", "play 1"]
    );
    assert!(health.failure().is_none());
    // The replaced stream already asked: its later reports send nothing. Even a
    // request for its generation that does arrive is stale and changes nothing.
    assert!(rerouter(&rerouters, 0).request());
    let stale = Rerouter::new(rerouter(&rerouters, 0).signals.clone(), 0);
    assert!(stale.request());
    assert!(rerouter(&rerouters, 1).request());
    log.wait_for("play 2");
    drop(follower);
    assert_eq!(log.events().last().map(String::as_str), Some("close 2"));
    assert_eq!(
        log.events()
            .iter()
            .filter(|e| e.starts_with("build"))
            .count(),
        3
    );
    assert!(health.failure().is_none());
}

#[test]
fn a_replacement_that_cannot_open_fails_the_source() {
    let health = AudioHealth::default();
    let (follower, log, rerouters) = follower(&health, 1);
    assert!(rerouter(&rerouters, 0).request());
    log.wait_for("refuse 1");
    let deadline = Instant::now() + Duration::from_secs(5);
    while health.failure().is_none() {
        assert!(
            Instant::now() < deadline,
            "the refused reopen stayed silent"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(
        health.failure(),
        Some(AudioCaptureError::NotFound(name)) if name == "new default"
    ));
    drop(follower);
    assert!(log.events().contains(&"close 0".to_owned()));
}

#[test]
fn an_endpoint_that_keeps_invalidating_fails_the_source() {
    let health = AudioHealth::default();
    let (follower, log, rerouters) = follower(&health, u64::MAX);
    for generation in 0..MAX_REOPENS {
        assert!(rerouter(&rerouters, generation).request());
        log.wait_for(&format!("play {}", generation + 1));
    }
    assert!(health.failure().is_none());
    assert!(rerouter(&rerouters, MAX_REOPENS).request());
    let deadline = Instant::now() + Duration::from_secs(5);
    while health.failure().is_none() {
        assert!(Instant::now() < deadline, "endless reopening was accepted");
        std::thread::sleep(Duration::from_millis(2));
    }
    drop(follower);
}

#[test]
fn closing_sources_are_not_reopened_and_close_their_stream() {
    let health = AudioHealth::default();
    let (follower, log, rerouters) = follower(&health, u64::MAX);
    health.begin_closing();
    assert!(rerouter(&rerouters, 0).request());
    drop(follower);
    assert_eq!(log.events(), ["build 0", "play 0", "close 0"]);
    // Nothing follows any more: a stream that has not asked yet falls back to its
    // failure report.
    let unasked = Rerouter::new(rerouter(&rerouters, 0).signals.clone(), 0);
    assert!(!unasked.request());
    assert!(!unasked.pending());
    assert!(health.failure().is_none());
}

#[test]
fn a_stream_asks_to_be_replaced_only_once() {
    let (signals, requests) = crossbeam_channel::unbounded();
    let rerouter = Rerouter::new(signals, 3);
    assert!(!rerouter.pending());
    // The error callback holds one clone; every clone sees the same request.
    let callback = rerouter.clone();
    assert!(callback.request());
    assert!(rerouter.pending() && callback.pending());
    assert!(rerouter.request() && callback.request());
    assert_eq!(requests.len(), 1, "a dying stream asked more than once");
    assert!(matches!(requests.try_recv(), Ok(Signal::Reopen(3))));
}
