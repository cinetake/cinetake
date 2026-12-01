//! Short proxy metadata transactions; native work belongs outside their guards.
use super::{CacheConfig, MediaCache, budget};
use std::io;
use std::sync::{MutexGuard, TryLockError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Initial,
    Reserve,
    RetireInvalid,
    Publish,
    Remove,
    Prune,
    Preparation,
}

pub(super) struct Guard<'a> {
    // Fields drop in declaration order: release the file lock before allowing
    // the next local transaction to contend for that same file.
    _budget: budget::Guard,
    _writer: MutexGuard<'a, ()>,
}

impl MediaCache {
    pub(super) fn transaction(&self, config: &CacheConfig, _stage: Stage) -> io::Result<Guard<'_>> {
        // All waits belong to workers. Share ordinary asset/revision/prune
        // coordination locally; independent owners still use the disk try-lock.
        let writer = match self.writes.try_lock() {
            Ok(writer) => writer,
            Err(TryLockError::WouldBlock) => {
                #[cfg(test)]
                self.observe(super::observation::Event::LocalWait(_stage));
                self.writes.lock().map_err(|_| poisoned())?
            }
            Err(TryLockError::Poisoned(_)) => return Err(poisoned()),
        };
        let result = budget::acquire(config);
        #[cfg(test)]
        self.observe(match &result {
            Ok(_) => super::observation::Event::Acquired(_stage),
            Err(error) => super::observation::Event::Rejected(_stage, error.kind()),
        });
        Ok(Guard {
            _budget: result?,
            _writer: writer,
        })
    }
}

fn poisoned() -> io::Error {
    io::Error::other("cache metadata mutex poisoned")
}
