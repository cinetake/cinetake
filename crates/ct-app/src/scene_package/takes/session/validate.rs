use super::{Canvas, Plan, PublicationPlan, RenderedContent, check, invalid};
use serde_json::Value;
use std::collections::BTreeSet;
use std::io;
use std::sync::atomic::AtomicBool;

pub(super) const MAX_SAFE: u64 = (1 << 53) - 1;
pub(super) const MAX_TAKES: usize = 4096;
pub(super) const MAX_EVENTS: u64 = 4096;
pub(super) const MAX_ENTRY: u64 = 40 * 1024 * 1024;
pub(super) const MAX_LEDGER: u64 = 256 * 1024 * 1024;

pub(super) fn assumption_reason(value: &str) -> io::Result<()> {
    // Include escaping in the bound: even previously created pending records
    // reserved enough space for this terminal event and its receipt (1024 bytes).
    if value.trim().is_empty() || value.len() > 254 || serde_json::to_vec(value)?.len() > 256 {
        return Err(invalid(
            "uncertainty resolution needs a nonempty explanation within 256 encoded JSON bytes",
        ));
    }
    Ok(())
}

pub(super) fn publication_ids(plan: &PublicationPlan) -> io::Result<()> {
    if !token(&plan.based_on.package_id, false)
        || !token(&plan.based_on.project_ref, false)
        || !token(&plan.based_on.revision, true)
        || plan.items.iter().any(|item| {
            !token(&item.input.take_id, false)
                || !token(&item.shot_id, false)
                || !token(&item.shot_revision, true)
        })
    {
        return Err(invalid(
            "publication identities must remain within their 128-byte token bounds",
        ));
    }
    Ok(())
}

pub(super) fn token(value: &str, revision: bool) -> bool {
    (1..=128).contains(&value.len())
        && value.bytes().all(|b| {
            b.is_ascii_alphanumeric() || b"_-".contains(&b) || revision && b".:".contains(&b)
        })
}
pub(super) fn canvas(value: &Canvas) -> io::Result<()> {
    if !(16..=8192).contains(&value.width)
        || !(16..=8192).contains(&value.height)
        || ![44100, 48000].contains(&value.sample_rate)
        || ![
            (24000, 1001),
            (24, 1),
            (25, 1),
            (30000, 1001),
            (30, 1),
            (50, 1),
            (60000, 1001),
            (60, 1),
        ]
        .contains(&(value.frame_num, value.frame_den))
    {
        return Err(invalid("invalid take canvas"));
    }
    Ok(())
}
pub(super) fn plan(value: &Plan, cancel: &AtomicBool) -> io::Result<()> {
    check(cancel)?;
    if !token(&value.package_id, false)
        || !token(&value.project_ref, false)
        || !token(&value.revision, true)
        || value.shots.is_empty()
        || value.shots.len() > 100_000
    {
        return Err(invalid("invalid guided session plan"));
    }
    canvas(&value.canvas)?;
    let mut ids = BTreeSet::new();
    for shot in &value.shots {
        check(cancel)?;
        if !token(&shot.id, false) || !token(&shot.revision, true) || !ids.insert(&shot.id) {
            return Err(invalid("invalid or duplicate planned shot"));
        }
    }
    json(&value.raw, 16 * 1024 * 1024, cancel)
}
pub(super) fn content(value: &RenderedContent, cancel: &AtomicBool) -> io::Result<()> {
    if value.bytes == 0 || value.bytes > MAX_SAFE {
        return Err(invalid("invalid stored take byte count"));
    }
    canvas(&value.canvas)?;
    json(&value.metadata, 128 * 1024, cancel)
}
fn json(value: &Value, max_bytes: usize, cancel: &AtomicBool) -> io::Result<()> {
    if !value.is_object() {
        return Err(invalid("session metadata must be an object"));
    }
    let mut stack = vec![(value, 0)];
    let mut count = 0;
    let mut encoded_bytes = 0usize;
    while let Some((item, depth)) = stack.pop() {
        check(cancel)?;
        count += 1;
        if depth > 32 || count > 1_000_000 {
            return Err(invalid("session metadata exceeds structural bounds"));
        }
        match item {
            Value::Object(map) => {
                if map.keys().any(|s| s.len() > 65_536) {
                    return Err(invalid("session metadata key too long"));
                }
                encoded_bytes += 2 + map.len().saturating_sub(1) + map.len();
                for key in map.keys() {
                    encoded_bytes += string_bytes(key);
                }
                stack.extend(map.values().map(|v| (v, depth + 1)));
            }
            Value::Array(items) => {
                if items.len() > 100_000 {
                    return Err(invalid("session metadata array too large"));
                }
                encoded_bytes += 2 + items.len().saturating_sub(1);
                stack.extend(items.iter().map(|v| (v, depth + 1)));
            }
            Value::String(s) if s.len() > 65_536 => {
                return Err(invalid("session metadata string too long"));
            }
            Value::String(s) => encoded_bytes += string_bytes(s),
            Value::Number(n) => encoded_bytes += n.to_string().len(),
            Value::Bool(true) | Value::Null => encoded_bytes += 4,
            Value::Bool(false) => encoded_bytes += 5,
        }
        if encoded_bytes > max_bytes {
            return Err(invalid("session metadata exceeds byte bound"));
        }
    }
    Ok(())
}

fn string_bytes(value: &str) -> usize {
    2 + value
        .chars()
        .map(|c| match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            '\u{0}'..='\u{1f}' => 6,
            _ => c.len_utf8(),
        })
        .sum::<usize>()
}

pub(super) fn timestamp(value: &str) -> io::Result<()> {
    // The normal capture clock uses UTC. The format also permits explicit
    // offsets; retain their exact text in replay rather than changing identity.
    if crate::scene_package::manifest::valid_timestamp(value) {
        Ok(())
    } else {
        Err(invalid(
            "capture timestamp must be an explicit valid date-time",
        ))
    }
}
