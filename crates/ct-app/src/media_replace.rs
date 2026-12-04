//! Probe replacement files off the UI thread, then commit a checked root edit.

use crate::ui::direction::ShowMirrored as _;
use std::path::PathBuf;

use crossbeam_channel::{Receiver, bounded};
use ct_i18n::tr;
use ct_model::media_replacement::{CursorPolicy, MediaReplacementError};
use ct_model::{MediaId, MediaInfo, MediaItem};
use egui::{Context, Id, Modal};

use crate::app::EditorApp;
use crate::media_library::{MEDIA_EXTENSIONS, cursor_sidecar, storable_path};
use crate::transcription_review::worker::SourceSnapshot;

type ProbeResult = Result<Prepared, String>;

struct Prepared {
    info: MediaInfo,
    source: SourceSnapshot,
    adjacent: Option<(PathBuf, SourceSnapshot)>,
}

#[derive(Default)]
pub struct State {
    dialog: Option<Replacement>,
}

struct Replacement {
    original: MediaItem,
    path: PathBuf,
    result: Option<Receiver<ProbeResult>>,
    ready: Option<Prepared>,
    /// None means the user has not yet made the required explicit choice.
    cursor: Option<CursorChoice>,
    error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CursorChoice {
    Keep,
    Remove,
    Adjacent,
}

impl State {
    pub fn is_busy(&self) -> bool {
        self.dialog.as_ref().is_some_and(|d| d.result.is_some())
    }
    pub fn is_open(&self) -> bool {
        self.dialog.is_some()
    }
}

pub fn request(ctx: &Context, app: &mut EditorApp, id: MediaId) {
    app.finish_live_edit();
    if let Some(path) = rfd::FileDialog::new()
        .set_title(tr("replace-title"))
        .add_filter(tr("replace-media-files"), MEDIA_EXTENSIONS)
        .pick_file()
    {
        begin(ctx, app, id, path);
    }
}

/// Shared entry point for file selection and integration tests. The worker owns
/// no editor references and cannot commit after the dialog has been discarded.
pub fn begin(ctx: &Context, app: &mut EditorApp, id: MediaId, path: PathBuf) {
    let Some(original) = app.root_project().media(id).cloned() else {
        return;
    };
    let Ok(path) = std::path::absolute(path) else {
        app.notify(tr("replace-probe-error"), true);
        return;
    };
    // Replace and Relink write this path into the project.
    if !storable_path(&path) {
        app.notify(tr("media-path-unstorable"), true);
        return;
    }
    app.finish_live_edit();
    let (tx, rx) = bounded(1);
    let worker_path = path.clone();
    let ctx = ctx.clone();
    let result = std::thread::Builder::new()
        .name("media-replacement-probe".into())
        .spawn(move || {
            let result = (|| {
                let source = SourceSnapshot::capture(&worker_path)?;
                let info = ct_media::probe(&worker_path).map_err(|error| error.to_string())?;
                let sidecar = worker_path.with_extension(ct_brand::CURSOR_EXT);
                let adjacent = SourceSnapshot::capture(&sidecar).ok().and_then(|snapshot| {
                    let path = cursor_sidecar(&worker_path, &info)?;
                    snapshot.matches(&path).then_some((path, snapshot))
                });
                if !source.matches(&worker_path) {
                    return Err("replacement source changed during probing".into());
                }
                Ok(Prepared {
                    info,
                    source,
                    adjacent,
                })
            })();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    if let Err(error) = result {
        log::warn!("could not start replacement probe: {error}");
        app.notify(tr("replace-probe-error"), true);
        return;
    }
    app.state.media_replace.dialog = Some(Replacement {
        original,
        path,
        result: Some(rx),
        ready: None,
        cursor: None,
        error: None,
    });
}

pub fn update(app: &mut EditorApp) {
    let Some(dialog) = app.state.media_replace.dialog.as_mut() else {
        return;
    };
    let Some(receiver) = &dialog.result else {
        return;
    };
    let completed = match receiver.try_recv() {
        Ok(result) => Some(result),
        Err(crossbeam_channel::TryRecvError::Empty) => None,
        Err(crossbeam_channel::TryRecvError::Disconnected) => {
            Some(Err("probe worker disconnected".into()))
        }
    };
    if let Some(result) = completed {
        dialog.result = None;
        match result {
            Ok(ready) => dialog.ready = Some(ready),
            Err(error) => {
                log::warn!("replacement probe failed: {error}");
                dialog.error = Some(tr("replace-probe-error"));
            }
        }
    }
}

pub(crate) fn error_key(error: MediaReplacementError) -> &'static str {
    match error {
        MediaReplacementError::NotFound => "replace-stale",
        MediaReplacementError::Incompatible => "replace-incompatible",
        MediaReplacementError::MissingStream => "replace-stream-missing",
        MediaReplacementError::TooShort => "replace-too-short",
    }
}

pub fn show(ctx: &Context, app: &mut EditorApp) {
    let Some(dialog) = app.state.media_replace.dialog.as_mut() else {
        return;
    };
    let mut apply = false;
    let mut cancel = false;
    let modal = Modal::new(Id::new("replace-media-dialog")).show_mirrored(ctx, |ui| {
        ui.set_max_width(480.0);
        ui.heading(tr("replace-title"));
        ui.label(&dialog.original.name);
        ui.label(dialog.path.display().to_string());
        ui.label(tr("replace-explanation"));
        if dialog.result.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("replace-probing"));
            });
        }
        if let Some(ready) = &dialog.ready {
            ui.separator();
            ui.label(tr("replace-cursor-title"));
            ui.radio_value(
                &mut dialog.cursor,
                Some(CursorChoice::Keep),
                tr("replace-cursor-keep"),
            );
            ui.radio_value(
                &mut dialog.cursor,
                Some(CursorChoice::Remove),
                tr("replace-cursor-remove"),
            );
            ui.add_enabled_ui(ready.adjacent.is_some(), |ui| {
                ui.radio_value(
                    &mut dialog.cursor,
                    Some(CursorChoice::Adjacent),
                    tr("replace-cursor-adjacent"),
                );
            });
        }
        if let Some(error) = &dialog.error {
            ui.colored_label(crate::theme::brand::RECORD, error);
        }
        ui.separator();
        ui.horizontal(|ui| {
            apply = ui
                .add_enabled(
                    dialog.ready.is_some() && dialog.cursor.is_some(),
                    egui::Button::new(tr("replace-apply")),
                )
                .clicked();
            cancel = ui.button(tr("dialog-cancel")).clicked();
        });
    });
    if cancel || modal.should_close() {
        app.state.media_replace = State::default();
    } else if apply {
        commit(app);
    }
}

fn commit(app: &mut EditorApp) {
    let Some(mut dialog) = app.state.media_replace.dialog.take() else {
        return;
    };
    if app.root_project().media(dialog.original.id) != Some(&dialog.original) {
        app.notify(tr("replace-stale"), true);
        return;
    }
    let Some(ready) = &dialog.ready else {
        return;
    };
    let policy = match dialog.cursor {
        Some(CursorChoice::Keep) => CursorPolicy::Keep,
        Some(CursorChoice::Remove) => CursorPolicy::Remove,
        Some(CursorChoice::Adjacent) => {
            let Some((path, _)) = &ready.adjacent else {
                return;
            };
            CursorPolicy::Replace(path.clone())
        }
        None => return,
    };
    if !ready.source.matches(&dialog.path)
        || (dialog.cursor == Some(CursorChoice::Adjacent)
            && ready
                .adjacent
                .as_ref()
                .is_some_and(|(path, file)| !file.matches(path)))
    {
        app.notify(tr("replace-stale"), true);
        return;
    }
    let mut updated = app.root_project().clone();
    if let Err(error) = updated.replace_media(
        dialog.original.id,
        dialog.path.clone(),
        ready.info.clone(),
        policy,
    ) {
        dialog.error = Some(tr(error_key(error)));
        app.state.media_replace.dialog = Some(dialog);
        return;
    }
    if app
        .edit_root("Replace media", |project| {
            *project = updated;
            Ok(())
        })
        .is_some()
    {
        // A checked successful replacement also retires equal-metadata assets.
        app.media.reload_path(app.doc.root_project(), &dialog.path);
        // The old source preview owns a decoder independent of the timeline cache.
        app.preview = None;
        // Accepted bytes can differ even when metadata/history did not change.
        // This requests runtime reload; the notice still means model acceptance,
        // not completion of asynchronous native cleanup or analysis.
        app.player
            .reload_sources(std::sync::Arc::new(app.doc.project().clone()));
        app.scene_cache = Default::default();
        app.state.camera.reload_sources();
        app.refresh_audio_levels();
        app.notify(tr("replace-complete"), false);
    }
}

#[cfg(test)]
pub(crate) mod reload_tests;
