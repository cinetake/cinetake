//! Explicit numbered-image discovery and a portable lossless video copy.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

mod conform;
pub use conform::conform;

pub const MAX_FRAMES: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequencePlan {
    pub frames: Vec<PathBuf>,
    pub first_number: u64,
    pub last_number: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum SequenceError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Media(#[from] crate::MediaError),
    #[error("choose a numbered image file")]
    Unnumbered,
    #[error("duplicate frame number {0}")]
    Duplicate(u64),
    #[error("missing frame number {0}")]
    Gap(u64),
    #[error("sequence is empty or exceeds {MAX_FRAMES} frames")]
    Count,
    #[error("frame rate must be between 1 and 240 fps")]
    FrameRate,
    #[error("input is not a single image: {0}")]
    NotImage(PathBuf),
    #[error("image dimensions differ: {0}")]
    Dimensions(PathBuf),
    #[error("cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, SequenceError>;

struct Numbered {
    prefix: Vec<u8>,
    suffix: Vec<u8>,
    number: u64,
}

fn numbered(path: &Path) -> Option<Numbered> {
    let stem = path.file_stem()?.as_encoded_bytes();
    let end = stem.iter().rposition(u8::is_ascii_digit)? + 1;
    let start = stem[..end]
        .iter()
        .rposition(|b| !b.is_ascii_digit())
        .map_or(0, |i| i + 1);
    let number = std::str::from_utf8(&stem[start..end]).ok()?.parse().ok()?;
    let mut suffix = stem[end..].to_vec();
    suffix.push(b'.');
    suffix.extend(
        path.extension()
            .unwrap_or_default()
            .as_encoded_bytes()
            .iter()
            .map(u8::to_ascii_lowercase),
    );
    Some(Numbered {
        prefix: stem[..start].to_vec(),
        suffix,
        number,
    })
}

/// Includes matching frames from the selected first number onwards. Explicit
/// numeric ordering makes zero padding optional; aliases and gaps are errors.
pub fn discover(first: &Path) -> Result<SequencePlan> {
    discover_with_cancel(first, &AtomicBool::new(false))
}

/// Cancelling discovery also stops walking large directories before a plan is built.
pub fn discover_with_cancel(first: &Path, cancel: &AtomicBool) -> Result<SequencePlan> {
    let check_cancel = || {
        if cancel.load(Ordering::Relaxed) {
            Err(SequenceError::Cancelled)
        } else {
            Ok(())
        }
    };
    check_cancel()?;
    if !first.is_file() {
        return Err(
            std::io::Error::new(std::io::ErrorKind::NotFound, first.display().to_string()).into(),
        );
    }
    let pattern = numbered(first).ok_or(SequenceError::Unnumbered)?;
    let parent = first
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut matches = Vec::new();
    for entry in std::fs::read_dir(parent)? {
        check_cancel()?;
        let path = entry?.path();
        let Some(candidate) = numbered(&path) else {
            continue;
        };
        if candidate.prefix == pattern.prefix
            && candidate.suffix == pattern.suffix
            && candidate.number >= pattern.number
            && path.is_file()
        {
            matches.push((candidate.number, path));
            if matches.len() > MAX_FRAMES {
                return Err(SequenceError::Count);
            }
        }
    }
    check_cancel()?;
    matches.sort_by_key(|entry| entry.0);
    check_cancel()?;
    if matches.is_empty() {
        return Err(SequenceError::Count);
    }
    for pair in matches.windows(2) {
        check_cancel()?;
        if pair[0].0 == pair[1].0 {
            return Err(SequenceError::Duplicate(pair[0].0));
        }
        if pair[0].0.checked_add(1) != Some(pair[1].0) {
            return Err(SequenceError::Gap(pair[0].0 + 1));
        }
    }
    Ok(SequencePlan {
        first_number: matches[0].0,
        last_number: matches.last().unwrap().0,
        frames: matches.into_iter().map(|entry| entry.1).collect(),
    })
}
