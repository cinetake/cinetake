//! Content-free finalization stages. Returned means control returned, including Err.

pub(crate) mod audio_summary;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

#[cfg(windows)]
const TARGET: &str = "ct_capture::recorder::finish";
static NEXT_OPERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Stop,
    Discard,
    Drop,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Discard => "discard",
            Self::Drop => "drop",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Operation,
    DropShutdown,
    Shutdown,
    Hooks,
    AudioHealth,
    Microphone,
    SystemAudio,
    ScreenCapture,
    EncoderJoin,
    CursorJoin,
    Webcam,
    Publication,
    Recycle,
    Remove,
    RegistryDiscard,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Self::Operation => "operation",
            Self::DropShutdown => "drop_shutdown",
            Self::Shutdown => "shutdown",
            Self::Hooks => "hooks",
            Self::AudioHealth => "audio_health",
            Self::Microphone => "microphone",
            Self::SystemAudio => "system_audio",
            Self::ScreenCapture => "screen_capture",
            Self::EncoderJoin => "encoder_join",
            Self::CursorJoin => "cursor_join",
            Self::Webcam => "webcam",
            Self::Publication => "publication",
            Self::Recycle => "recycle",
            Self::Remove => "remove",
            Self::RegistryDiscard => "registry_discard",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Begin,
    Returned,
    Unwinding,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Self::Begin => "begin",
            Self::Returned => "returned",
            Self::Unwinding => "unwinding",
        }
    }
}

/// Retained on a Recorder so unwinding into its Drop keeps the original identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Identity {
    pid: u32,
    operation: u64,
    kind: Kind,
    since: Instant,
}

impl Identity {
    pub fn new(kind: Kind) -> Self {
        Self {
            pid: std::process::id(),
            operation: NEXT_OPERATION.fetch_add(1, Ordering::Relaxed),
            kind,
            since: Instant::now(),
        }
    }
}

/// No pathname, device label, error/panic payload or media/input data is accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Event {
    pub(crate) pid: u32,
    pub(crate) operation: u64,
    pub(crate) kind: Kind,
    pub(crate) stage: Stage,
    pub(crate) phase: Phase,
    pub(crate) elapsed_ms: u128,
}

impl Event {
    fn line(self) -> String {
        format!(
            "pid={} operation={} kind={} stage={} phase={} elapsed_ms={}",
            self.pid,
            self.operation,
            self.kind.name(),
            self.stage.name(),
            self.phase.name(),
            self.elapsed_ms
        )
    }
}

#[cfg(windows)]
fn log_event(event: Event) {
    log::info!(target: TARGET, "{}", event.line());
}

pub(crate) struct Trace<Emit: Fn(Event) = fn(Event)> {
    identity: Identity,
    emit: Emit,
}

#[cfg(windows)]
impl Trace<fn(Event)> {
    pub fn logging(identity: Identity) -> Self {
        Self::new(identity, log_event)
    }
}

impl<Emit: Fn(Event)> Trace<Emit> {
    pub fn new(identity: Identity, emit: Emit) -> Self {
        Self { identity, emit }
    }

    fn event(&self, stage: Stage, phase: Phase) {
        let event = Event {
            pid: self.identity.pid,
            operation: self.identity.operation,
            kind: self.identity.kind,
            stage,
            phase,
            elapsed_ms: self.identity.since.elapsed().as_millis(),
        };
        (self.emit)(event);
    }

    /// The callback's value/error passes through unchanged. Panics are not caught.
    pub fn step<T>(&self, stage: Stage, work: impl FnOnce() -> T) -> T {
        self.event(stage, Phase::Begin);
        let mut span = Span {
            trace: self,
            stage,
            returned: false,
        };
        let value = work();
        span.returned = true;
        drop(span);
        value
    }
}

struct Span<'a, Emit: Fn(Event)> {
    trace: &'a Trace<Emit>,
    stage: Stage,
    returned: bool,
}

impl<Emit: Fn(Event)> Drop for Span<'_, Emit> {
    fn drop(&mut self) {
        self.trace.event(
            self.stage,
            if self.returned {
                Phase::Returned
            } else {
                Phase::Unwinding
            },
        );
    }
}

#[cfg(test)]
#[path = "finish_trace/tests.rs"]
mod tests;
