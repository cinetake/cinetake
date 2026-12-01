//! Copies a bounded, complete cursor-log prefix without changing the original.

use std::io::{self, BufRead, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine;
use ct_model::cursor::CursorRecord;

const MAX_LINE: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorPrefix {
    pub bytes: u64,
    pub records: u64,
    pub truncated: bool,
}

/// Recovery deliberately stops at the first malformed or unterminated record.
/// Ordinary imports retain their existing, more tolerant parser.
pub fn copy_cursor_prefix(
    mut input: impl BufRead,
    mut output: impl Write,
    cancel: &AtomicBool,
) -> io::Result<CursorPrefix> {
    let mut result = CursorPrefix {
        bytes: 0,
        records: 0,
        truncated: false,
    };
    let mut line = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "recovery cancelled",
            ));
        }
        line.clear();
        let count = input
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if count == 0 {
            break;
        }
        let valid = count as u64 <= MAX_LINE
            && line.last() == Some(&b'\n')
            && serde_json::from_slice::<CursorRecord>(&line)
                .is_ok_and(|record| valid_record(&record, result.records == 0));
        if !valid {
            result.truncated = true;
            break;
        }
        output.write_all(&line)?;
        result.bytes += count as u64;
        result.records += 1;
    }
    if result.records == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "cursor log has no valid header",
        ));
    }
    output.flush()?;
    Ok(result)
}

fn valid_record(record: &CursorRecord, first: bool) -> bool {
    match record {
        CursorRecord::Header {
            version,
            width,
            height,
        } => first && *version == 1 && (1..=16384).contains(width) && (1..=16384).contains(height),
        _ if first => false,
        CursorRecord::Image {
            width,
            height,
            rgba,
            ..
        } => {
            let Some(expected) = u64::from(*width)
                .checked_mul(u64::from(*height))
                .and_then(|pixels| pixels.checked_mul(4))
            else {
                return false;
            };
            expected > 0
                && expected <= MAX_LINE
                && base64::engine::general_purpose::STANDARD
                    .decode(rgba)
                    .is_ok_and(|bytes| bytes.len() as u64 == expected)
        }
        CursorRecord::Move { t, x, y, .. } | CursorRecord::Click { t, x, y, .. } => {
            *t >= ct_model::Time::ZERO && x.is_finite() && y.is_finite()
        }
        CursorRecord::Key { t, .. } | CursorRecord::Marker { t, .. } => *t >= ct_model::Time::ZERO,
        CursorRecord::Drawing { t, event } => *t >= ct_model::Time::ZERO && event.valid([16384; 2]),
    }
}
