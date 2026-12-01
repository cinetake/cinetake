use super::*;
use crate::win::{InputEvent, hook_startup};
use crossbeam_channel::{TryRecvError, unbounded};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, ThreadId};

pub const SAVED_ERROR: u32 = 1234;
pub const CLEANUP_ERROR: u32 = 9999;
pub const WORKER_ID: u32 = 77;

#[derive(Clone, Copy)]
pub enum Failure {
    None,
    Install(InputHookKind),
    Panic(InputHookKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Open(InputHookKind),
    Release(InputHookKind, ThreadId, ThreadId),
    Ack(Result<u32, InputHookError>, bool),
    Pump,
    End,
}

type Trace = Arc<Mutex<Vec<Event>>>;

fn record(trace: &Trace, event: Event) {
    trace
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .push(event);
}

struct Handle {
    kind: InputHookKind,
    creator: ThreadId,
    trace: Trace,
    last_error: Arc<AtomicU32>,
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.last_error.store(CLEANUP_ERROR, Ordering::SeqCst);
        record(
            &self.trace,
            Event::Release(self.kind, self.creator, thread::current().id()),
        );
    }
}

pub struct Case {
    pub result: Option<Result<u32, InputHookError>>,
    pub events: Vec<Event>,
    pub routing_before_cleanup: bool,
    pub disconnected_before_cleanup: bool,
    pub last_error: u32,
    pub worker: ThreadId,
}

/// Real Rust worker and production ownership/ack code; the pump never blocks.
/// All routing is local, and no native function or OS thread identifier is used.
pub fn execute(keys: bool, failure: Failure, lose_receiver: bool) -> Case {
    let trace: Trace = Arc::new(Mutex::new(Vec::new()));
    let slot = Arc::new(HookSink::new(None));
    let last_error = Arc::new(AtomicU32::new(0));
    let (input_tx, input_rx) = unbounded::<InputEvent>();
    let (ready_tx, ready_rx) = mpsc::channel();
    let receiver = if lose_receiver {
        drop(ready_rx);
        None
    } else {
        Some(ready_rx)
    };
    let worker_slot = slot.clone();
    let worker_trace = trace.clone();
    let worker_error = last_error.clone();
    let thread = thread::spawn(move || {
        hook_startup::prepare(&worker_slot, input_tx, keys, || {
            let open_trace = worker_trace.clone();
            let ack_trace = worker_trace.clone();
            let pump_trace = worker_trace.clone();
            run(
                &worker_slot,
                keys,
                move |kind| {
                    record(&open_trace, Event::Open(kind));
                    match failure {
                        Failure::Install(at) if at == kind => {
                            worker_error.store(SAVED_ERROR, Ordering::SeqCst);
                            Err(InputHookError::Install {
                                kind,
                                code: worker_error.load(Ordering::SeqCst),
                            })
                        }
                        Failure::Panic(at) if at == kind => {
                            std::panic::panic_any("generated hook installation panic");
                        }
                        _ => Ok(Handle {
                            kind,
                            creator: thread::current().id(),
                            trace: open_trace.clone(),
                            last_error: worker_error.clone(),
                        }),
                    }
                },
                || WORKER_ID,
                |result| {
                    let present = worker_slot.lock().expect("local routing").is_some();
                    record(&ack_trace, Event::Ack(result, present));
                    ready_tx.send(result).is_ok()
                },
                || record(&pump_trace, Event::Pump),
            );
        })();
        record(&worker_trace, Event::End);
    });
    let worker = thread.thread().id();
    let result = match receiver {
        Some(ready) => match accept(thread, ready) {
            Ok((thread, id)) => {
                // The successful baseline may also return a panicked worker.
                // Finish that owned join before checking the expected error.
                let _ = thread.join();
                Some(Ok(id))
            }
            Err(error) => Some(Err(error)),
        },
        None => {
            let _ = thread.join();
            None
        }
    };
    let routing_before_cleanup = slot.lock().expect("local routing").is_some();
    let disconnected_before_cleanup =
        matches!(input_rx.try_recv(), Err(TryRecvError::Disconnected));
    // Simulate only the successful parent's ordinary routing release. This is
    // always done before assertions, including the intentionally failing baseline.
    *slot.lock().expect("local routing") = None;
    let events = trace.lock().expect("generated trace").clone();
    Case {
        result,
        events,
        routing_before_cleanup,
        disconnected_before_cleanup,
        last_error: last_error.load(Ordering::SeqCst),
        worker,
    }
}

pub fn installed_error(kind: InputHookKind) -> InputHookError {
    InputHookError::Install {
        kind,
        code: SAVED_ERROR,
    }
}

pub fn assert_releases(case: &Case, kinds: &[InputHookKind]) {
    let released: Vec<_> = case
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Release(kind, creator, dropper) => Some((*kind, *creator, *dropper)),
            _ => None,
        })
        .collect();
    assert_eq!(released.len(), kinds.len());
    for ((kind, creator, dropper), expected) in released.iter().zip(kinds) {
        assert_eq!(kind, expected);
        assert_eq!(*creator, case.worker);
        assert_eq!(*dropper, case.worker);
        assert_ne!(*dropper, thread::current().id());
    }
}
