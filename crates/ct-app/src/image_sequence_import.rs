//! A cancellable image-sequence draft; only a completed video copy enters history.

use crate::app::EditorApp;
use crate::ui::tools::Tool;
use crossbeam_channel::{Receiver, TryRecvError, bounded};
use ct_i18n::tr;
use ct_media::image_sequence::{SequenceError, SequencePlan};
use ct_model::{FrameRate, MediaItem};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

mod worker;
pub use worker::{ImportedAsset, import_to_folder};

pub struct Draft {
    pub first: PathBuf,
    pub name: String,
    pub frame_rate: FrameRate,
    pub output_dir: PathBuf,
    pub plan: Option<SequencePlan>,
    pub error: Option<String>,
}

impl Draft {
    pub fn valid(&self) -> bool {
        self.plan.is_some()
            && !self.name.trim().is_empty()
            && !self.output_dir.as_os_str().is_empty()
            && valid_rate(self.frame_rate)
    }
}

pub fn valid_rate(rate: FrameRate) -> bool {
    rate.num > 0
        && rate.den > 0
        && rate.num <= i32::MAX as u32
        && rate.den <= i32::MAX as u32
        && (1.0..=240.0).contains(&rate.as_f64())
}

#[derive(Default)]
pub struct State {
    pub draft: Option<Draft>,
    worker: Option<Worker>,
}

struct Worker {
    receiver: Receiver<Result<Completed, SequenceError>>,
    cancel: Arc<AtomicBool>,
    done: Arc<AtomicU64>,
    total: u64,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
enum Completed {
    Discovered(SequencePlan),
    Imported(ImportedAsset),
}

impl State {
    pub fn is_open(&self) -> bool {
        self.draft.is_some()
    }
    pub fn is_busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn progress(&self) -> Option<(u64, u64)> {
        self.worker
            .as_ref()
            .map(|w| (w.done.load(Ordering::Relaxed), w.total))
    }
    pub fn cancel(&mut self) {
        self.worker = None;
        self.draft = None;
    }
}

pub fn open(app: &mut EditorApp) {
    app.finish_live_edit();
    app.state.image_sequence.cancel();
    app.state.image_sequence.draft = Some(Draft {
        first: PathBuf::new(),
        name: String::new(),
        frame_rate: app.frame_rate(),
        output_dir: crate::settings::app_dirs()
            .map(|d| d.data_local_dir().join("imported-assets"))
            .unwrap_or_default(),
        plan: None,
        error: None,
    });
}

/// Separate from the native picker so scripted workflows use the same discovery.
pub fn choose_first(ctx: &egui::Context, app: &mut EditorApp, first: PathBuf) {
    if app.state.image_sequence.is_busy() {
        return;
    }
    let Some(draft) = &mut app.state.image_sequence.draft else {
        return;
    };
    draft.name = first
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    draft.first = first.clone();
    draft.plan = None;
    draft.error = None;
    spawn(ctx, &mut app.state.image_sequence, 0, move |cancel, _| {
        ct_media::image_sequence::discover_with_cancel(&first, cancel).map(Completed::Discovered)
    });
}

pub fn start(ctx: &egui::Context, app: &mut EditorApp) {
    if app.state.image_sequence.is_busy() {
        return;
    }
    let Some(draft) = &mut app.state.image_sequence.draft else {
        return;
    };
    if !draft.valid() {
        return;
    }
    // The finished copy lands in this folder and its path in the project.
    if !crate::media_library::storable_path(&draft.output_dir) {
        draft.error = Some(tr("media-path-unstorable"));
        return;
    }
    draft.error = None;
    let plan = draft.plan.clone().unwrap();
    let (rate, folder, name) = (
        draft.frame_rate,
        draft.output_dir.clone(),
        draft.name.trim().to_owned(),
    );
    spawn(
        ctx,
        &mut app.state.image_sequence,
        plan.frames.len() as u64,
        move |cancel, progress| {
            import_to_folder(&plan, rate, &folder, &name, cancel, |done, _| {
                progress.store(done, Ordering::Relaxed);
            })
            .map(Completed::Imported)
        },
    );
}

fn spawn(
    ctx: &egui::Context,
    state: &mut State,
    total: u64,
    work: impl FnOnce(&AtomicBool, &AtomicU64) -> Result<Completed, SequenceError> + Send + 'static,
) {
    let (tx, rx) = bounded(1);
    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicU64::new(0));
    let (worker_cancel, worker_done, ctx) = (cancel.clone(), done.clone(), ctx.clone());
    match std::thread::Builder::new()
        .name("image-sequence-import".into())
        .spawn(move || {
            let result = work(&worker_cancel, &worker_done);
            let _ = tx.send(result);
            ctx.request_repaint();
        }) {
        Ok(_) => {
            state.worker = Some(Worker {
                receiver: rx,
                cancel,
                done,
                total,
            })
        }
        Err(error) => {
            log::warn!("image-sequence worker: {error}");
            if let Some(draft) = &mut state.draft {
                draft.error = Some(tr("sequence-error-io"));
            }
        }
    }
}

pub fn update(app: &mut EditorApp) {
    let Some(worker) = &app.state.image_sequence.worker else {
        return;
    };
    let result = match worker.receiver.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err(SequenceError::Io(std::io::Error::other(
            "sequence worker disconnected",
        ))),
    };
    app.state.image_sequence.worker = None;
    match result {
        Ok(Completed::Discovered(plan)) => {
            if let Some(draft) = &mut app.state.image_sequence.draft {
                draft.plan = Some(plan);
            }
        }
        Ok(Completed::Imported(mut asset)) => {
            let id = app.media.reserve_id(app.doc.root_project());
            let id = app.edit_root(&tr("sequence-title"), |project| {
                project.media.push(MediaItem {
                    id,
                    path: asset.path.clone(),
                    name: asset.name.clone(),
                    info: asset.info.clone(),
                    cursor: None,
                    provenance: None,
                });
                Ok(id)
            });
            if let Some(id) = id {
                asset.retain();
                app.state.selected_media = Some(id);
                app.state.active_tool = Tool::Media;
                app.settings.show_tools = true;
                app.state.image_sequence.cancel();
                app.notify(tr("sequence-complete"), false);
            }
        }
        Err(error) => {
            log::warn!("image-sequence import: {error}");
            if let Some(draft) = &mut app.state.image_sequence.draft {
                draft.error = Some(error_text(&error));
            }
        }
    }
}

fn error_text(error: &SequenceError) -> String {
    match error {
        SequenceError::Duplicate(number) => {
            return ct_i18n::tr!("sequence-error-duplicate", number = number.to_string());
        }
        SequenceError::Gap(number) => {
            return ct_i18n::tr!("sequence-error-gap", number = number.to_string());
        }
        SequenceError::NotImage(path) => {
            return ct_i18n::tr!("sequence-error-image", file = path.display().to_string());
        }
        SequenceError::Dimensions(path) => {
            return ct_i18n::tr!("sequence-error-size", file = path.display().to_string());
        }
        _ => {}
    }
    tr(match error {
        SequenceError::Unnumbered => "sequence-error-numbered",
        SequenceError::Count => "sequence-error-count",
        SequenceError::FrameRate => "sequence-error-rate",
        SequenceError::Duplicate(_)
        | SequenceError::Gap(_)
        | SequenceError::NotImage(_)
        | SequenceError::Dimensions(_) => unreachable!("handled above"),
        SequenceError::Cancelled => "sequence-cancelled",
        SequenceError::Io(_) | SequenceError::Media(_) => "sequence-error-io",
    })
}
