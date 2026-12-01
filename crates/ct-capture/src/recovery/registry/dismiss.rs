//! Dismissal becomes visible only after its owned marker has been synchronized.
use super::*;
use std::fs::{self, File};

pub(super) fn dismiss(registry: &Registry, id: &str) -> io::Result<()> {
    dismiss_with(registry, id, File::sync_all)
}

fn dismiss_with(
    registry: &Registry,
    id: &str,
    sync: impl FnOnce(&File) -> io::Result<()>,
) -> io::Result<()> {
    if !storage::valid_id(id) {
        return Err(storage::invalid("invalid session identifier"));
    }
    let dir = registry.root.join(id);
    let lease = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("lease"))?;
    storage::lock(&lease)?;
    let destination = dir.join(DISMISSED);
    if destination.is_file() {
        // An already-visible marker is idempotent; never open or alter it.
        return Ok(());
    }
    let temporary = dir.join(format!(".dismissed-{}.tmp", storage::identifier()));
    publish_marker(&temporary, &destination, sync)
}

fn publish_marker(
    temporary: &Path,
    destination: &Path,
    sync: impl FnOnce(&File) -> io::Result<()>,
) -> io::Result<()> {
    let mut pending = PendingMarker::create(temporary)?;
    sync(pending.file.as_ref().expect("owned marker is open"))?;
    drop(pending.file.take());
    // Same-directory hard linking commits without replacing a racing destination.
    // No copy fallback: it would expose an unflushed final marker again. A
    // filesystem without hard links returns an error and keeps the offer visible.
    fs::hard_link(&pending.path, destination)
    // Only best-effort removal of our temporary name follows a successful commit.
}

struct PendingMarker {
    path: PathBuf,
    file: Option<File>,
}

impl PendingMarker {
    fn create(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        Ok(Self {
            path: path.to_owned(),
            file: Some(file),
        })
    }
}

impl Drop for PendingMarker {
    fn drop(&mut self) {
        // Close first, including on sync failure/unwind, before removing our name.
        drop(self.file.take());
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests;
