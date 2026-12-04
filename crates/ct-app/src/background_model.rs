//! Optional background removal model (V7): one pinned file, set up explicitly.
//!
//! Opening the setup contacts nothing. The person either downloads the pinned file
//! from its publisher into a new folder inside a parent folder they choose (Windows)
//! or selects an existing copy. Either way its exact size and SHA-256 are checked
//! before its path is saved in the user settings; the file is checked again before
//! every use. Cinetake never moves, replaces or deletes the file.
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, TryRecvError};
use sha2::{Digest, Sha256};

use crate::EditorApp;
#[cfg(windows)]
use crate::model_fetch::Request;
use crate::model_fetch::{Failure, Pin, Publisher};

mod panel;
pub(crate) use panel::show_window;

/// The Robust Video Matting MobileNetV3 model (GPL-3.0) as its publisher released it.
pub(crate) const FILE_NAME: &str = "rvm_mobilenetv3_fp32.onnx";
const URL: &str = "https://github.com/PeterL1n/RobustVideoMatting/releases/download/v1.0.0/rvm_mobilenetv3_fp32.onnx";
pub(crate) const BYTES: u64 = 14_975_696;
pub(crate) const SHA256: &str = "88d4531297118f595bf2fd60f6f566aec2e559393802d1f436c380f0cbbd2828";
/// The folder a download creates in the chosen parent folder.
pub(crate) const DIRECTORY: &str = "background-removal-rvm-mobilenetv3";
pub(crate) const PUBLISHER_URL: &str = "https://github.com/PeterL1n/RobustVideoMatting";
pub(crate) const LICENSE_URL: &str =
    "https://github.com/PeterL1n/RobustVideoMatting/blob/master/LICENSE";

pub(crate) fn model_pin() -> Pin {
    Pin {
        name: FILE_NAME,
        url: URL.into(),
        bytes: BYTES,
        sha: SHA256.into(),
    }
}

/// Why a file is not the supported model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mismatch {
    /// The path does not name a readable regular file.
    Missing,
    /// It has another size (in bytes).
    Size(u64),
    /// It has the right size but other content.
    Content,
    Unreadable(String),
}

impl Mismatch {
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Missing => ct_i18n::tr("bgr-model-missing"),
            Self::Size(bytes) => ct_i18n::tr!(
                "bgr-model-wrong-size",
                bytes = bytes.to_string(),
                expected = BYTES.to_string()
            ),
            Self::Content => ct_i18n::tr("bgr-model-wrong-content"),
            Self::Unreadable(error) => ct_i18n::tr!("bgr-model-unreadable", error = error.as_str()),
        }
    }
}

/// Whether `path` is exactly the pinned file: a regular file of its size and SHA-256.
fn verify_pin(path: &Path, pin: &Pin) -> Result<(), Mismatch> {
    read_pin(path, pin).map(drop)
}

/// The bytes of the pinned file at `path`, read once and checked: a regular file of
/// its size and SHA-256. Reads at most one byte more than the expected size, so a
/// file that changes meanwhile is refused rather than used unchecked.
pub(crate) fn read_pin(path: &Path, pin: &Pin) -> Result<Vec<u8>, Mismatch> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => return Err(Mismatch::Missing),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Mismatch::Missing),
        Err(error) => return Err(Mismatch::Unreadable(error.to_string())),
    };
    if metadata.len() != pin.bytes {
        return Err(Mismatch::Size(metadata.len()));
    }
    let unreadable = |error: io::Error| Mismatch::Unreadable(error.to_string());
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(pin.bytes as usize + 1)
        .map_err(|error| Mismatch::Unreadable(error.to_string()))?;
    File::open(path)
        .map_err(unreadable)?
        .take(pin.bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 != pin.bytes {
        // Changed while being read.
        return Err(Mismatch::Size(bytes.len() as u64));
    }
    if format!("{:x}", Sha256::digest(&bytes)) != pin.sha {
        return Err(Mismatch::Content);
    }
    Ok(bytes)
}

/// `path` without the `\\?\` prefix of a canonical local disk path, as people see
/// it; other paths are kept as they are.
fn plain(path: PathBuf) -> PathBuf {
    use std::path::{Component, Prefix};
    match path.components().next() {
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::VerbatimDisk(_)) => {
            match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
                Some(text) => PathBuf::from(text),
                None => path,
            }
        }
        _ => path,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    Idle,
    Downloading,
    Cancelling,
    Cancelled,
    /// Downloaded and verified but not adopted (cancelled or closed meanwhile).
    Saved(PathBuf),
    /// Verified and saved in the settings.
    Selected(PathBuf),
    Failed(String),
}

/// What the settings' model file was found to be the last time it was checked.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Saved {
    Unchecked,
    Checking,
    Ready,
    Invalid(Mismatch),
}

struct Download {
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Result<PathBuf, Failure>>,
}

/// A worker checking one file.
struct Check {
    path: PathBuf,
    /// The person chose this file; a good one is saved in the settings.
    adopt: bool,
    result: Receiver<Result<(), Mismatch>>,
}

type Repaint = Arc<dyn Fn() + Send + Sync>;

pub(crate) struct State {
    pub(crate) open: bool,
    parent: Option<PathBuf>,
    download: Option<Download>,
    progress: Arc<AtomicU64>,
    check: Option<Check>,
    status: Status,
    saved: Saved,
    /// The pinned file and publisher; tests replace them with a loopback source.
    pin: Pin,
    publisher: Publisher,
    #[cfg(test)]
    loopback: bool,
    #[cfg(test)]
    folder_picker: Option<Box<dyn FnMut() -> Option<PathBuf> + Send>>,
    #[cfg(test)]
    file_picker: Option<Box<dyn FnMut() -> Option<PathBuf> + Send>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: false,
            parent: None,
            download: None,
            progress: Arc::default(),
            check: None,
            status: Status::Idle,
            saved: Saved::Unchecked,
            pin: model_pin(),
            publisher: Publisher::GitHubRelease,
            #[cfg(test)]
            loopback: false,
            #[cfg(test)]
            folder_picker: None,
            #[cfg(test)]
            file_picker: None,
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        // Detach: the worker owns its native handles and staging cleanup.
        self.cancel();
    }
}

impl State {
    pub(crate) fn busy(&self) -> bool {
        self.download.is_some()
    }

    /// Starts the download into a new folder of the chosen parent folder.
    fn start(&mut self, repaint: Repaint) -> bool {
        if self.busy() || !cfg!(windows) {
            return false;
        }
        let Some(parent) = self.parent.clone() else {
            return false;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&cancel);
        let progress = Arc::clone(&self.progress);
        progress.store(0, Ordering::Relaxed);
        let pin = self.pin.clone();
        let publisher = self.publisher;
        #[cfg(test)]
        let loopback = self.loopback;
        let worker = std::thread::Builder::new()
            .name("ct-background-model-download".into())
            .spawn(move || {
                #[cfg(windows)]
                let result = {
                    let pins = [pin];
                    let request = Request {
                        directory: DIRECTORY,
                        stage_prefix: ".ct-background-model-",
                        user_agent: "BackgroundRemovalModelSetup/1",
                        publisher,
                        pins: &pins,
                        #[cfg(test)]
                        loopback,
                    };
                    crate::model_fetch::download(&parent, &request, &signal, &progress, &*repaint)
                        .map(|folder| plain(folder.join(pins[0].name)))
                };
                #[cfg(not(windows))]
                let result = {
                    let _ = (parent, pin, publisher, signal, progress);
                    Err(Failure::Other("bgr-model-windows".into()))
                };
                repaint();
                result
            });
        match worker {
            Ok(handle) => {
                self.download = Some(Download { cancel, handle });
                self.status = Status::Downloading;
            }
            Err(error) => self.status = Status::Failed(error.to_string()),
        }
        true
    }

    pub(crate) fn cancel(&mut self) {
        if let Some(download) = &self.download {
            download.cancel.store(true, Ordering::Release);
            self.status = Status::Cancelling;
        }
    }

    /// The finished download: the model's path when it was published and not cancelled.
    fn poll_download(&mut self) -> Option<PathBuf> {
        if !self
            .download
            .as_ref()
            .is_some_and(|download| download.handle.is_finished())
        {
            return None;
        }
        let download = self.download.take().expect("finished download");
        let cancelled = download.cancel.load(Ordering::Acquire);
        let result = download
            .handle
            .join()
            .unwrap_or_else(|_| Err(Failure::Other("cap-model-download-failed".into())));
        match result {
            // Publication is permanent even when Cancel or Close won the race.
            Ok(path) if cancelled => {
                self.status = Status::Saved(path);
                None
            }
            Ok(path) => Some(path),
            Err(Failure::Cancelled) => {
                self.status = Status::Cancelled;
                None
            }
            Err(Failure::Other(_)) if cancelled => {
                self.status = Status::Cancelled;
                None
            }
            Err(Failure::Other(error)) => {
                self.status = Status::Failed(error);
                None
            }
        }
    }

    /// Checks `path` on a worker; with `adopt`, a good file is then saved.
    fn check(&mut self, path: PathBuf, adopt: bool, repaint: Repaint) {
        let (sender, receiver) = crossbeam_channel::bounded(1);
        let pin = self.pin.clone();
        let checked = path.clone();
        let worker = std::thread::Builder::new()
            .name("ct-background-model-check".into())
            .spawn(move || {
                let _ = sender.send(verify_pin(&checked, &pin));
                repaint();
            });
        match worker {
            Ok(_) => {
                if !adopt {
                    self.saved = Saved::Checking;
                }
                self.check = Some(Check {
                    path,
                    adopt,
                    result: receiver,
                });
            }
            Err(error) => {
                let mismatch = Mismatch::Unreadable(error.to_string());
                if adopt {
                    self.status = Status::Failed(ct_i18n::tr!(
                        "bgr-model-select-failed",
                        reason = mismatch.message()
                    ));
                } else {
                    self.saved = Saved::Invalid(mismatch);
                }
            }
        }
    }

    fn checking(&self) -> bool {
        self.check.is_some()
    }
}

fn repaint_for(ctx: &egui::Context) -> Repaint {
    let ctx = ctx.clone();
    Arc::new(move || ctx.request_repaint())
}

/// Opens the setup and checks the model file saved in the settings, if any.
pub(crate) fn open(app: &mut EditorApp, ctx: &egui::Context) {
    let state = &mut app.state.background_model;
    state.open = true;
    if let Some(path) = app.settings.background_removal_model.clone()
        && !state.checking()
    {
        state.check(path, false, repaint_for(ctx));
    }
}

/// Saves `path` as the model in the settings (or forgets the model with `None`).
fn select(app: &mut EditorApp, path: Option<PathBuf>) {
    app.settings.background_removal_model = path.clone();
    app.save_settings();
    let state = &mut app.state.background_model;
    match path {
        Some(path) => {
            state.saved = Saved::Ready;
            state.status = Status::Selected(path);
        }
        None => {
            state.saved = Saved::Unchecked;
            state.status = Status::Idle;
        }
    }
}

/// Collects finished downloads and checks. Closing the setup cancels a download.
pub(crate) fn update(app: &mut EditorApp, ctx: &egui::Context) {
    let state = &mut app.state.background_model;
    if !state.open {
        state.cancel();
    }
    let downloaded = state.poll_download();
    if state.busy() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    if let Some(path) = downloaded {
        if state.open {
            select(app, Some(path));
        } else {
            state.status = Status::Saved(path);
        }
    }
    let state = &mut app.state.background_model;
    let Some(check) = &state.check else {
        return;
    };
    let result = match check.result.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err(Mismatch::Unreadable(String::new())),
    };
    let check = state.check.take().expect("finished check");
    if check.adopt {
        match result {
            Ok(()) => select(app, Some(check.path)),
            Err(mismatch) => {
                state.status = Status::Failed(ct_i18n::tr!(
                    "bgr-model-select-failed",
                    reason = mismatch.message()
                ));
            }
        }
    } else if app.settings.background_removal_model.as_ref() == Some(&check.path) {
        // The settings may have changed while the saved file was checked.
        state.saved = match result {
            Ok(()) => Saved::Ready,
            Err(mismatch) => Saved::Invalid(mismatch),
        };
    } else {
        state.saved = Saved::Unchecked;
    }
}

#[cfg(test)]
mod tests;
