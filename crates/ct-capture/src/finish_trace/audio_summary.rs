//! Content-free source counters sampled only after the producer close returns.

use super::{Event, Kind, Stage, Trace};
use crate::audio::{AudioDiagnostics, AudioSnapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Microphone,
    SystemAudio,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Self::Microphone => "microphone",
            Self::SystemAudio => "system_audio",
        }
    }

    fn stage(self) -> Stage {
        match self {
            Self::Microphone => Stage::Microphone,
            Self::SystemAudio => Stage::SystemAudio,
        }
    }
}

/// Deliberately accepts no source label, path, PCM or free-form error payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) pid: u32,
    pub(crate) operation: u64,
    pub(crate) kind: Kind,
    pub(crate) source: Source,
    pub(crate) counters: AudioSnapshot,
}

impl Summary {
    fn line(self) -> String {
        let c = self.counters;
        format!(
            "pid={} operation={} kind={} source={} sample_rate={} callbacks={} callback_frames={} queue_dropped_frames={} provisional_origins={} chain_starts={} chain_restarts={}",
            self.pid,
            self.operation,
            self.kind.name(),
            self.source.name(),
            c.sample_rate,
            c.callbacks,
            c.callback_frames,
            c.queue_dropped_frames,
            c.provisional_origins,
            c.chain_starts,
            c.chain_restarts,
        )
    }

    #[cfg(windows)]
    pub(crate) fn log(self) {
        log::info!(target: "ct_capture::recorder::audio_summary", "{}", self.line());
    }
}

impl<Emit: Fn(Event)> Trace<Emit> {
    /// The WASAPI owner closes and joins its producer here. The handle outlives
    /// that close so a final in-flight callback is included in the snapshot.
    /// An absent or non-returning source has no completed summary. The existing
    /// step still emits its normal return/unwind events and propagates panics.
    pub(crate) fn close_audio<S>(
        &self,
        source: &mut Option<S>,
        role: Source,
        diagnostics: impl FnOnce(&S) -> AudioDiagnostics,
        emit: impl FnOnce(Summary),
    ) {
        let diagnostics = source.as_ref().map(diagnostics);
        self.step(role.stage(), || *source = None);
        if let Some(diagnostics) = diagnostics {
            emit(Summary {
                pid: self.identity.pid,
                operation: self.identity.operation,
                kind: self.identity.kind,
                source: role,
                counters: diagnostics.snapshot(),
            });
        }
    }
}

#[cfg(test)]
mod tests;
