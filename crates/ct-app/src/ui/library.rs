//! Persistent reusable compositions and effect presets in the left drawer.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, bounded};
use ct_i18n::tr;
use ct_model::{ClipId, Time};
use egui::{RichText, ScrollArea, Sense, Ui};

use crate::app::EditorApp;
use crate::asset_library::{
    AssetEntry, AssetKind, AssetLibrary, LibraryError, LibraryScan, selection,
};
use crate::theme::Palette;
use crate::ui::widgets::accessible_name;

mod commands;
pub use commands::LibraryCommand;

#[derive(Clone)]
pub struct LibraryPayload(pub AssetEntry);

struct SaveJob {
    cancel: Arc<AtomicBool>,
    result: Receiver<crate::asset_library::Result<AssetEntry>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for SaveJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct LibraryState {
    /// Overridable for isolated tests and portable application-data deployments.
    pub root: Option<PathBuf>,
    pub name: String,
    pub filter: String,
    pub selected: Option<String>,
    scan: Option<LibraryScan>,
    job: Option<SaveJob>,
}

impl Default for LibraryState {
    fn default() -> Self {
        Self {
            root: AssetLibrary::default_path(),
            name: String::new(),
            filter: String::new(),
            selected: None,
            scan: None,
            job: None,
        }
    }
}

impl LibraryState {
    pub fn is_saving(&self) -> bool {
        self.job.is_some()
    }
    pub fn refresh(&mut self) {
        self.scan = None;
    }
}

fn error_text(error: &LibraryError) -> String {
    tr(match error {
        LibraryError::InvalidName => "library-error-name",
        LibraryError::DuplicateName => "library-error-duplicate",
        LibraryError::InvalidAsset => "library-error-invalid",
        LibraryError::NewerVersion => "library-error-newer",
        LibraryError::MissingFile(_) => "library-error-missing",
        LibraryError::InvalidSelection => "library-error-selection",
        LibraryError::Cancelled => "library-cancelled",
        LibraryError::Io(_) => "library-error-io",
    })
}

fn report(app: &mut EditorApp, error: LibraryError) {
    log::warn!("library operation failed: {error:?}");
    app.notify(
        error_text(&error),
        !matches!(error, LibraryError::Cancelled),
    );
}

/// Poll even while a different drawer is open, so errors and completion are visible.
pub fn update(app: &mut EditorApp) {
    let completed = app
        .state
        .library
        .job
        .as_ref()
        .and_then(|job| match job.result.try_recv() {
            Ok(result) => Some(result),
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                Some(Err(LibraryError::InvalidAsset))
            }
            Err(crossbeam_channel::TryRecvError::Empty) => None,
        });
    if let Some(result) = completed {
        app.state.library.job = None;
        match result {
            Ok(entry) => {
                app.state.library.selected = Some(entry.id);
                app.state.library.refresh();
                app.notify(tr("library-saved"), false);
            }
            Err(error) => report(app, error),
        }
    }
}

fn save(app: &mut EditorApp, ctx: &egui::Context, kind: AssetKind) {
    if app.state.library.is_saving() {
        return;
    }
    app.finish_live_edit();
    app.state.active_tool = super::tools::Tool::Library;
    app.settings.show_tools = true;
    if app.state.library.name.trim().is_empty() {
        request_name(ctx);
        app.notify(tr("library-enter-name"), false);
        return;
    }
    let Some(root) = app.state.library.root.clone() else {
        return;
    };
    let source = if kind == AssetKind::Template {
        app.doc.editor.root_project()
    } else {
        app.project()
    };
    let project = match selection::capture(source, &app.state.selection, kind) {
        Ok(project) => project,
        Err(error) => {
            report(app, error);
            return;
        }
    };
    let name = app.state.library.name.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    let task_cancel = cancel.clone();
    let (sender, receiver) = bounded(1);
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("library-save".into())
        .spawn(move || {
            let result =
                AssetLibrary::new(root).save_cancellable(&name, kind, &project, &task_cancel);
            let _ = sender.send(result);
            ctx.request_repaint();
        });
    match spawned {
        Ok(thread) => {
            app.state.library.job = Some(SaveJob {
                cancel,
                result: receiver,
                thread: Some(thread),
            })
        }
        Err(error) => report(app, LibraryError::Io(error)),
    }
}

fn request_name(ctx: &egui::Context) {
    // The drawer may not have been drawn in this pass. Focus only once its input
    // exists in the AccessKit tree, rather than publishing a dangling focus ID.
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("focus_library_asset_name"), true));
    ctx.request_repaint();
}

pub fn apply_entry(
    app: &mut EditorApp,
    entry: &AssetEntry,
    target: Option<(usize, Time)>,
    clip: Option<ClipId>,
) {
    // Drops can target an entry other than the selected tile. Keep their scope
    // guard at the shared application boundary as well as in command eligibility.
    if entry.kind != AssetKind::Template && app.is_focused_scope_locked() {
        return;
    }
    if entry.kind == AssetKind::Composition
        && target.is_some_and(|(track, _)| {
            app.project()
                .timeline
                .tracks
                .get(track)
                .is_none_or(|track| track.locked)
        })
    {
        return;
    }
    if entry.kind == AssetKind::Effects
        && !match clip {
            Some(id) => commands::editable_effect_targets(app, &[id]),
            None => commands::editable_effect_targets(app, &app.state.selection),
        }
    {
        return;
    }
    // Replacing the document drops its UI state and would cancel an active save.
    if entry.kind == AssetKind::Template && app.state.library.is_saving() {
        return;
    }
    let Some(root) = app.state.library.root.clone() else {
        return;
    };
    let mut asset = match AssetLibrary::new(root).load(&entry.id) {
        Ok(asset) => asset,
        Err(error) => {
            report(app, error);
            return;
        }
    };
    let reserved = app.media.reservations_for(app.doc.root_project());
    match entry.kind {
        AssetKind::Template => {
            // Older or externally saved assets may still contain private transcripts.
            // Strip only the new project's copy; never rewrite the stored asset.
            asset.transcripts = Default::default();
            app.request(crate::app::Pending::FromTemplate(Box::new(asset)));
        }
        AssetKind::Composition => {
            let playhead = app.state.playhead;
            if let Some(id) = app.edit("Insert library asset", |project| {
                let (track, at) = match target {
                    Some(target) => target,
                    None => {
                        let track = project.timeline.tracks.len();
                        project.timeline.add_track(track);
                        (track, playhead)
                    }
                };
                project.reserve_media_ids(&reserved);
                selection::insert(project, &asset, &entry.name, track, at)
            }) {
                app.set_selection(vec![id]);
                app.media.observe_project(app.doc.root_project());
            }
        }
        AssetKind::Effects => {
            let ids = clip
                .map(|id| vec![id])
                .unwrap_or_else(|| app.state.selection.clone());
            let video_only = asset
                .timeline
                .clips_recursive()
                .iter()
                .any(|clip| clip.effects.freeze.is_some());
            if video_only
                && ids.iter().any(|id| {
                    app.project().timeline.clip(*id).is_some_and(|clip| {
                        !matches!(
                            clip.source,
                            ct_model::ClipSource::Media {
                                video_stream: Some(_),
                                ..
                            }
                        )
                    })
                })
            {
                app.notify(tr("fx-freeze-video-only"), true);
                return;
            }
            if app
                .edit("Apply library preset", |project| {
                    project.reserve_media_ids(&reserved);
                    selection::apply_effects(project, &asset, &ids)
                })
                .is_some()
            {
                app.media.observe_project(app.doc.root_project());
            }
        }
    }
}

fn apply_command(kind: AssetKind) -> LibraryCommand {
    match kind {
        AssetKind::Composition => LibraryCommand::Insert,
        AssetKind::Effects => LibraryCommand::ApplyEffects,
        AssetKind::Template => LibraryCommand::NewFromTemplate,
    }
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    update(app);
    let Some(root) = app.state.library.root.clone() else {
        ui.label(tr("library-unavailable"));
        return;
    };
    let library = AssetLibrary::new(root);
    if app.state.library.scan.is_none() {
        match library.scan() {
            Ok(scan) => app.state.library.scan = Some(scan),
            Err(error) => {
                report(app, error);
                return;
            }
        }
    }
    let name = ui.add(
        egui::TextEdit::singleline(&mut app.state.library.name)
            .id(egui::Id::new("library_asset_name"))
            .hint_text(tr("library-name")),
    );
    accessible_name(&name, &tr("library-name"));
    if ui
        .ctx()
        .data_mut(|data| data.remove_temp::<bool>(egui::Id::new("focus_library_asset_name")))
        .unwrap_or(false)
    {
        name.request_focus();
    }
    name.on_hover_text(tr("library-name"));
    let busy = app.state.library.is_saving();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!busy, egui::Button::new(tr("library-save-template")))
            .clicked()
        {
            save(app, ui.ctx(), AssetKind::Template);
        }
        if ui
            .add_enabled(
                !busy && !app.state.selection.is_empty(),
                egui::Button::new(tr("library-save-selection")),
            )
            .clicked()
        {
            save(app, ui.ctx(), AssetKind::Composition);
        }
        if ui
            .add_enabled(
                !busy && app.state.selection.len() == 1,
                egui::Button::new(tr("library-save-effects")),
            )
            .clicked()
        {
            save(app, ui.ctx(), AssetKind::Effects);
        }
    });
    if busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(tr("library-saving"));
            if ui.button(tr("library-cancel")).clicked()
                && let Some(job) = &app.state.library.job
            {
                job.cancel.store(true, Ordering::Release);
            }
        });
    }
    ui.separator();
    let filter = ui.add(
        egui::TextEdit::singleline(&mut app.state.library.filter).hint_text(tr("library-search")),
    );
    accessible_name(&filter, &tr("library-search"));
    filter.on_hover_text(tr("library-search"));
    if ui.button(tr("library-refresh")).clicked() {
        app.state.library.refresh();
    }
    let entries = app
        .state
        .library
        .scan
        .as_ref()
        .map(|scan| scan.entries.clone())
        .unwrap_or_default();
    if app
        .state
        .library
        .scan
        .as_ref()
        .is_some_and(|scan| scan.invalid > 0)
    {
        ui.label(RichText::new(tr("library-invalid-entries")).color(palette.text_weak));
    }
    if entries.is_empty() {
        ui.label(tr("library-empty"));
    }
    let query = app.state.library.filter.to_lowercase();
    ScrollArea::vertical()
        .id_salt("asset_library")
        .show(ui, |ui| {
            for entry in entries
                .iter()
                .filter(|entry| entry.name.to_lowercase().contains(&query))
            {
                ui.push_id(&entry.id, |ui| {
                    let selected = app.state.library.selected.as_ref() == Some(&entry.id);
                    let response = ui.add(
                        egui::Button::new(&entry.name)
                            .selected(selected)
                            .sense(Sense::click_and_drag()),
                    );
                    if entry.kind != AssetKind::Template {
                        response.dnd_set_drag_payload(LibraryPayload(entry.clone()));
                    }
                    if response.clicked() {
                        app.state.library.selected = Some(entry.id.clone());
                        app.state.library.name = entry.name.clone();
                    }
                    if response.double_clicked() {
                        app.state.library.selected = Some(entry.id.clone());
                        apply_command(entry.kind).execute(app, ui.ctx());
                    }
                    ui.label(
                        RichText::new(tr(match entry.kind {
                            AssetKind::Composition => "library-composition",
                            AssetKind::Effects => "library-effects",
                            AssetKind::Template => "library-template",
                        }))
                        .small()
                        .color(palette.text_weak),
                    );
                });
            }
        });
    if let Some(entry) = entries
        .iter()
        .find(|entry| Some(&entry.id) == app.state.library.selected.as_ref())
    {
        ui.separator();
        let command = apply_command(entry.kind);
        if ui
            .add_enabled(command.enabled(app), egui::Button::new(command.label()))
            .clicked()
        {
            command.execute(app, ui.ctx());
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new(tr("library-rename")))
                .clicked()
            {
                match library.rename(&entry.id, &app.state.library.name) {
                    Ok(()) => app.state.library.refresh(),
                    Err(error) => report(app, error),
                }
            }
            if ui
                .add_enabled(!busy, egui::Button::new(tr("library-remove")))
                .on_hover_text(tr("library-remove-hint"))
                .clicked()
            {
                match library.archive(&entry.id) {
                    Ok(()) => {
                        app.state.library.selected = None;
                        app.state.library.refresh();
                    }
                    Err(error) => report(app, error),
                }
            }
        });
    }
}

#[cfg(test)]
#[path = "library/transcript_tests.rs"]
mod transcript_tests;

#[cfg(test)]
mod template_tests {
    use super::*;

    #[test]
    fn applying_a_template_waits_for_an_active_library_save() {
        let context = egui::Context::default();
        let mut app = EditorApp::new(&context, crate::app::tests::settings(), None, None);
        let (_sender, receiver) = bounded(1);
        app.state.library.job = Some(SaveJob {
            cancel: Arc::new(AtomicBool::new(false)),
            result: receiver,
            thread: None,
        });
        let before = app.root_project().clone();
        let entry = AssetEntry {
            id: "not-loaded-while-saving".into(),
            name: "Template".into(),
            kind: AssetKind::Template,
            duration: Time::ZERO,
        };
        apply_entry(&mut app, &entry, None, None);
        assert_eq!(app.root_project(), &before);
        assert!(app.state.library.is_saving());
        assert!(app.state.pending.is_none());
        assert!(app.state.notice.is_none());
    }
}
