//! Cursor-shape recovery and movement records, independent of native acquisition.

use std::collections::HashMap;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use ct_model::Time;
use ct_model::cursor::{CursorImage, CursorRecord, CursorWriter};

const RETRY_DELAY: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct CursorSamples {
    images: HashMap<usize, u32>,
    last: Option<([i32; 2], u32, bool)>,
    last_failure: Option<Instant>,
}

impl CursorSamples {
    pub(super) fn record<W: Write>(
        &mut self,
        writer: &mut CursorWriter<W>,
        (position, handle, visible): ([i32; 2], usize, bool),
        now: Instant,
        time: impl FnOnce() -> Time,
        acquire: impl FnOnce(usize) -> Option<CursorImage>,
    ) -> io::Result<()> {
        let id = self.image(writer, handle, now, acquire)?;
        if self.last != Some((position, id, visible)) {
            writer.write(&CursorRecord::Move {
                t: time(),
                x: position[0] as f32,
                y: position[1] as f32,
                image: id,
                visible,
            })?;
            self.last = Some((position, id, visible));
        }
        Ok(())
    }

    fn image<W: Write>(
        &mut self,
        writer: &mut CursorWriter<W>,
        handle: usize,
        now: Instant,
        acquire: impl FnOnce(usize) -> Option<CursorImage>,
    ) -> io::Result<u32> {
        if let Some(id) = self.images.get(&handle) {
            return Ok(*id);
        }
        if self
            .last_failure
            .is_some_and(|last| now.saturating_duration_since(last) < RETRY_DELAY)
        {
            return Ok(0);
        }
        let Some(image) = acquire(handle) else {
            self.last_failure = Some(now);
            // Positive IDs are published only with a successfully written image.
            // A later, different shape cannot retroactively resolve this sample.
            return Ok(0);
        };
        let id = u32::try_from(self.images.len())
            .ok()
            .and_then(|count| count.checked_add(1))
            .ok_or_else(|| io::Error::other("too many recorded cursor shapes"))?;
        writer.image(id, &image)?;
        self.images.insert(handle, id);
        self.last_failure = None;
        Ok(id)
    }
}

#[cfg(test)]
mod tests;
