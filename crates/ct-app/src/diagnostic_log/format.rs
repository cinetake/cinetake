//! Fixed-capacity, target-specific grammars for content-free recorder events.

use std::fmt::{self, Write};

// The widest audio summary is 322 ASCII bytes, plus its final newline.
pub(super) const LINE_BYTES: usize = 323;

#[derive(Clone, Copy)]
pub(super) struct StageLine {
    bytes: [u8; LINE_BYTES],
    len: usize,
}

pub(super) fn accepts(level: log::Level, target: &str) -> bool {
    level == log::Level::Info && matches!(target, super::TARGET | super::AUDIO_TARGET)
}

impl StageLine {
    pub fn from_record(record: &log::Record<'_>) -> Option<Self> {
        // Neither arbitrary-target nor wrong-level arguments are formatted by
        // this sink, even if their Display implementation has side effects.
        if !accepts(record.level(), record.target()) {
            return None;
        }
        let mut line = Self {
            bytes: [0; LINE_BYTES],
            len: 0,
        };
        fmt::write(&mut line, *record.args()).ok()?;
        let text = std::str::from_utf8(&line.bytes[..line.len]).ok()?;
        let valid = match record.target() {
            super::TARGET => valid(text),
            super::AUDIO_TARGET => valid_audio(text),
            _ => false,
        };
        if !valid {
            return None;
        }
        // write_str has already reserved this byte, including at maximum width.
        line.bytes[line.len] = b'\n';
        line.len += 1;
        Some(line)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

impl Write for StageLine {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        // Reserve the final newline and reject rather than truncate a record.
        if text.len() > LINE_BYTES.saturating_sub(1 + self.len) {
            return Err(fmt::Error);
        }
        self.bytes[self.len..self.len + text.len()].copy_from_slice(text.as_bytes());
        self.len += text.len();
        Ok(())
    }
}

fn number<T: std::str::FromStr>(field: &str, prefix: &str) -> bool {
    let Some(value) = field.strip_prefix(prefix) else {
        return false;
    };
    !value.is_empty()
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && (value.len() == 1 || !value.starts_with('0'))
        && value.parse::<T>().is_ok()
}

fn valid(text: &str) -> bool {
    let mut fields = text.split(' ');
    let [
        Some(pid),
        Some(operation),
        Some(kind),
        Some(stage),
        Some(phase),
        Some(elapsed),
    ] = std::array::from_fn(|_| fields.next())
    else {
        return false;
    };
    fields.next().is_none()
        && number::<u32>(pid, "pid=")
        && number::<u64>(operation, "operation=")
        && matches!(kind, "kind=stop" | "kind=discard" | "kind=drop")
        && matches!(
            stage,
            "stage=operation"
                | "stage=drop_shutdown"
                | "stage=shutdown"
                | "stage=hooks"
                | "stage=audio_health"
                | "stage=microphone"
                | "stage=system_audio"
                | "stage=screen_capture"
                | "stage=encoder_join"
                | "stage=cursor_join"
                | "stage=webcam"
                | "stage=publication"
                | "stage=recycle"
                | "stage=remove"
                | "stage=registry_discard"
        )
        && matches!(phase, "phase=begin" | "phase=returned" | "phase=unwinding")
        && number::<u128>(elapsed, "elapsed_ms=")
}

fn valid_audio(text: &str) -> bool {
    let mut fields = text.split(' ');
    let [
        Some(pid),
        Some(operation),
        Some(kind),
        Some(source),
        Some(sample_rate),
        Some(callbacks),
        Some(callback_frames),
        Some(queue_dropped_frames),
        Some(provisional_origins),
        Some(chain_starts),
        Some(chain_restarts),
    ] = std::array::from_fn(|_| fields.next())
    else {
        return false;
    };
    fields.next().is_none()
        && number::<u32>(pid, "pid=")
        && number::<u64>(operation, "operation=")
        && matches!(kind, "kind=stop" | "kind=discard" | "kind=drop")
        && matches!(source, "source=microphone" | "source=system_audio")
        && number::<u32>(sample_rate, "sample_rate=")
        && sample_rate != "sample_rate=0"
        && number::<u64>(callbacks, "callbacks=")
        && number::<u64>(callback_frames, "callback_frames=")
        && number::<u64>(queue_dropped_frames, "queue_dropped_frames=")
        && number::<u64>(provisional_origins, "provisional_origins=")
        && number::<u64>(chain_starts, "chain_starts=")
        && number::<u64>(chain_restarts, "chain_restarts=")
}
