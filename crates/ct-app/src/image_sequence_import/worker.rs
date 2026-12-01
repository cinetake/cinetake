use ct_media::image_sequence::{SequenceError, SequencePlan};
use ct_model::{FrameRate, MediaInfo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// The completed copy is removed unless the editor adopts it. Closing a dialog
/// drops a queued result safely, even if its worker already finished publishing.
pub struct ImportedAsset {
    pub path: PathBuf,
    pub name: String,
    pub info: MediaInfo,
    retained: bool,
}
impl ImportedAsset {
    pub fn retain(&mut self) {
        self.retained = true;
    }
}
impl Drop for ImportedAsset {
    fn drop(&mut self) {
        if !self.retained {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

pub fn import_to_folder(
    plan: &SequencePlan,
    rate: FrameRate,
    folder: &Path,
    name: &str,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
) -> Result<ImportedAsset, SequenceError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(SequenceError::Cancelled);
    }
    std::fs::create_dir_all(folder)?;
    let staging = tempfile::Builder::new()
        .prefix(".sequence-")
        .suffix(".mkv")
        .tempfile_in(folder)?
        .into_temp_path();
    let info = ct_media::image_sequence::conform(plan, rate, &staging, cancel, progress)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(SequenceError::Cancelled);
    }
    std::fs::OpenOptions::new()
        .write(true)
        .open(&staging)?
        .sync_all()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = folder.join(format!(
        "sequence-{stamp}-{}-{}.mkv",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    staging
        .persist_noclobber(&path)
        .map_err(|error| error.error)?;
    let asset = ImportedAsset {
        path,
        name: name.to_owned(),
        info,
        retained: false,
    };
    if cancel.load(Ordering::Relaxed) {
        return Err(SequenceError::Cancelled);
    }
    Ok(asset)
}
