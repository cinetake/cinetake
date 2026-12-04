use super::{admission, jobs, panel, recovery, session, workspace::Workspace};
use crate::ui::direction::ShowMirrored as _;
use crate::{EditorApp, scoped_editor::EditorOwner};
use ct_model::{ClipId, Time};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

mod actions;
mod projection;
mod recording;
#[cfg(all(test, windows))]
mod tests;
mod work;
pub(crate) use recording::{
    defer_managed_import, recording_defaults, recording_output, recording_take, setup_dialog,
    take_starter,
};

pub struct Review {
    pub(super) open: bool,
    session: Option<session::Session>,
    snapshot: Option<session::State>,
    folder: Option<PathBuf>,
    selected_shot: Option<String>,
    selected_take: Option<String>,
    workspace: Option<Working>,
    native: Option<crate::automation::recording::Take>,
    worker: Option<Worker>,
    ready: Option<Box<jobs::Batch>>,
    reviewing: bool,
    dirty_declarations: bool,
    view: panel::ViewModel,
    form: panel::ExportForm,
    status: Option<String>,
    stamp: Option<Stamp>,
    transition: Arc<()>,
    progress: Arc<Mutex<Option<panel::Progress>>>,
    sequence: Option<u64>,
    preview: Option<crate::scene_package::preview::Preview>,
    recovered: Option<recovery::Recovered>,
    remembered: Option<(PathBuf, recovery::RememberedPublication)>,
    import_owner: Option<crate::automation::recording::Take>,
    recovery_ack: bool,
    clock: fn() -> String,
    context: Option<egui::Context>,
    #[cfg(test)]
    folder_fixture: Option<PathBuf>,
    #[cfg(test)]
    setup_fixture: Option<crate::ui::recorder::RecorderDialog>,
    #[cfg(test)]
    starter_fixture: Option<crate::ui::recorder::ApprovedStarter>,
}
impl Default for Review {
    fn default() -> Self {
        let form = panel::ExportForm {
            rights_source: crate::scene_package::manifest::Rights::default().source,
            ..Default::default()
        };
        Self {
            open: false,
            session: None,
            snapshot: None,
            folder: None,
            selected_shot: None,
            selected_take: None,
            workspace: None,
            native: None,
            worker: None,
            ready: None,
            reviewing: false,
            dirty_declarations: false,
            view: panel::ViewModel::default(),
            form,
            status: None,
            stamp: None,
            transition: Arc::new(()),
            progress: Default::default(),
            sequence: None,
            preview: None,
            recovered: None,
            remembered: None,
            import_owner: None,
            recovery_ack: false,
            clock: crate::recording_paths::utc_recording_stamp,
            context: None,
            #[cfg(test)]
            folder_fixture: None,
            #[cfg(test)]
            setup_fixture: None,
            #[cfg(test)]
            starter_fixture: None,
        }
    }
}
impl Review {
    pub fn is_busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn is_reviewing(&self) -> bool {
        self.is_busy()
            || self.reviewing
            || (self.open && self.state().is_some_and(|s| s.pending.is_some()))
    }
    fn state(&self) -> Option<&session::State> {
        self.session
            .as_ref()
            .map(|s| s.snapshot())
            .or(self.snapshot.as_ref())
    }
    fn cancel(&mut self) {
        if let Some(worker) = &self.worker {
            worker.cancel.store(true, Ordering::Release);
        }
        self.ready = None;
        self.reviewing = false;
        self.form.reviewed = false;
        self.stamp = None;
        self.preview = None;
        self.recovered = None;
    }
    fn error(&mut self, error: impl std::fmt::Display) {
        self.status = Some(error.to_string());
        self.sequence = None;
    }
}
impl Drop for Review {
    fn drop(&mut self) {
        self.cancel();
        if let Some(mut worker) = self.worker.take()
            && let Some(thread) = worker.thread.take()
        {
            let _ = thread.join();
        }
    }
}
struct Working {
    take_id: String,
    authority: Workspace,
    owner: EditorOwner,
    document: u64,
    path: PathBuf,
}
impl Working {
    fn new(app: &EditorApp, take_id: String, authority: Workspace) -> Self {
        Self {
            take_id,
            authority,
            owner: app.doc.editor.owner(),
            document: app.doc.instance_id(),
            path: app.doc.path.clone().expect("saved take workspace"),
        }
    }
    fn owns(&self, app: &EditorApp) -> bool {
        self.owner == app.doc.editor.owner()
            && self.document == app.doc.instance_id()
            && app.doc.path.as_ref() == Some(&self.path)
    }
}
struct Worker {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<work::Completion>>,
    stage: panel::JobStage,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

struct Stamp {
    project: Arc<ct_model::Project>,
    owner: EditorOwner,
    document: u64,
    epoch: u64,
    revision: u64,
    path: Option<PathBuf>,
    focus: Vec<ClipId>,
    selection: Vec<ClipId>,
    range: Option<(Time, Time)>,
    transition: Arc<()>,
}
impl Stamp {
    fn capture(app: &EditorApp) -> Self {
        Self {
            project: Arc::new(app.root_project().clone()),
            owner: app.doc.editor.owner(),
            document: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.path.clone(),
            focus: app.doc.editor.path().to_vec(),
            selection: app.state.selection.clone(),
            range: app.state.timeline.range,
            transition: app.takes.transition.clone(),
        }
    }
    fn current(&self, app: &EditorApp) -> bool {
        self.owner == app.doc.editor.owner()
            && self.project.as_ref() == app.root_project()
            && self.document == app.doc.instance_id()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.path == app.doc.path
            && self.focus == app.doc.editor.path()
            && self.selection == app.state.selection
            && self.range == app.state.timeline.range
            && Arc::ptr_eq(&self.transition, &app.takes.transition)
            && !app.has_open_live_edit()
            && !app.is_dragging_edit()
            && !app.is_recorder_open()
            && !app.is_placing_recording()
            && !app.is_placing_narration()
    }
}

fn idle(app: &EditorApp) -> bool {
    cfg!(windows)
        && !app.is_recorder_open()
        && !app.is_placing_recording()
        && !app.is_placing_narration()
        && !app.has_open_live_edit()
        && !app.is_dragging_edit()
        && app.state.pending.is_none()
        && app.state.export_dialog.is_none()
        && app.state.export_run.is_none()
        && app.state.batch_export.is_none()
        && !app.state.project_package.is_busy()
        && !app.state.media_replace.is_open()
        && !app.state.image_sequence.is_open()
        && !app.state.project_format.is_open()
        && !app.state.project_theme.open
        && app.state.quick_layout.is_none()
        && !app.state.fullscreen_preview.is_open()
        && !app.state.recorder_region.is_open()
        && !app.training_review.is_open()
        && !app.timed_layout_review.is_open()
        && !app.screenshot_tutorial.is_open()
        && !app.custom_color.is_open()
        && !app.scene_package.is_open()
        && !app.scene_package.is_busy()
        && !app.shotlist.is_reviewing()
        && !app.transcription_review.is_busy()
        && !app.alignment_review.is_busy()
        && !app.automation.is_busy()
        && !app.state.show_preferences
}
pub fn can_open(app: &EditorApp) -> bool {
    idle(app) && !app.takes.is_busy()
}
pub fn open(app: &mut EditorApp) {
    if can_open(app) {
        app.takes.open = true;
        app.takes.sequence = None;
    }
}
pub fn selection_changed(app: &mut EditorApp) {
    app.takes.transition = Arc::new(());
    if app.takes.stamp.is_some() {
        app.takes.cancel();
        app.takes.error(ct_i18n::tr("shotlist-stale"));
    }
}

pub fn update(app: &mut EditorApp, ctx: &egui::Context) {
    app.takes.context = Some(ctx.clone());
    recording::observe(app, ctx);
    let current = app
        .takes
        .stamp
        .as_ref()
        .is_some_and(|stamp| stamp.current(app));
    if app.takes.stamp.is_some() && !current {
        app.takes.cancel();
        app.takes.error(ct_i18n::tr("shotlist-stale"));
    }
    let finished = app
        .takes
        .worker
        .as_ref()
        .is_some_and(|worker| worker.thread.as_ref().is_some_and(|t| t.is_finished()));
    if finished {
        let mut worker = app.takes.worker.take().expect("finished owned take job");
        let revoked = worker.cancel.load(Ordering::Acquire);
        let opening = worker.stage == panel::JobStage::Opening;
        match worker.thread.take().expect("owned job").join() {
            Ok(mut completion) => {
                let keep = current && app.takes.open && !revoked;
                if !opening || (completion.opened && keep) {
                    app.takes.session = completion.session;
                    app.takes.snapshot = None;
                    if let Some(session) = &app.takes.session {
                        app.takes.folder = Some(session.root().to_owned());
                    }
                }
                if completion.remembering {
                    let owner = app.takes.import_owner.take();
                    if let Some(owner) = owner {
                        if keep
                            && owner.belongs_to(app)
                            && app.takes.native.as_ref().is_some_and(|n| n.same(&owner))
                        {
                            if let Some((recording, guard)) = completion.remembered.take() {
                                match guard.validate_names() {
                                    Ok(()) => {
                                        app.takes.remembered =
                                            Some((recording.path.clone(), guard));
                                        app.import_managed_take(recording, Some(owner));
                                    }
                                    Err(e) => {
                                        owner.set(crate::automation::protocol::RecordingState::Recoverable);
                                        app.takes.error(e);
                                    }
                                }
                            } else {
                                owner.set(crate::automation::protocol::RecordingState::Recoverable);
                            }
                        } else {
                            owner.set(crate::automation::protocol::RecordingState::Recoverable);
                        }
                    }
                    app.takes.stamp = None;
                }
                if let Some(verified) = completion.verified.take() {
                    if keep
                        && app.takes.selected_take.as_deref() == Some(verified.take_id())
                        && let Some(mut session) = app.takes.session.take()
                    {
                        let result = verified.complete(&mut session, app, &AtomicBool::new(false));
                        app.takes.session = Some(session);
                        match result {
                            Ok(_) => app.takes.status = Some(ct_i18n::tr("take-session-kept")),
                            Err(e) => app.takes.error(e),
                        }
                    }
                    app.takes.stamp = None;
                }
                if let Some(recovered) = completion.recovered.take() {
                    app.takes.stamp = None;
                    if keep && let Err(e) = actions::adopt_recovery(app, recovered) {
                        app.takes.error(e);
                    }
                }
                if completion.prepared && keep {
                    app.takes.ready = completion.batch;
                    app.takes.reviewing = true;
                    app.takes.form.reviewed = false;
                    // Refused declarations were packaged as neutral defaults; the
                    // user's own entries still need a successful package review.
                    app.takes.dirty_declarations =
                        jobs::check_declarations(&app.takes.form).is_err();
                }
                if completion.opened && keep {
                    app.takes.workspace = None;
                    app.takes.native = None;
                    app.takes.selected_take = None;
                    app.takes.selected_shot = None;
                    app.takes.stamp = None;
                }
                if completion.published {
                    app.takes.ready = None;
                    app.takes.reviewing = false;
                    app.takes.stamp = None;
                    app.takes.form.reviewed = false;
                    app.takes.status = Some(ct_i18n::tr("scene-package-saved"));
                }
                if let Some(error) = completion.error {
                    app.takes.error(error);
                }
                app.takes.sequence = None;
            }
            Err(_) => {
                if let Some(owner) = app.takes.import_owner.take() {
                    owner.set(crate::automation::protocol::RecordingState::Recoverable);
                }
                app.takes.remembered = None;
                app.takes.snapshot = None;
                app.takes.cancel();
                app.takes.error(
                    "Take worker failed; reopen the retained session to inspect its journal",
                );
            }
        }
    }
    if let Some(preview) = &mut app.takes.preview {
        preview.update(ctx);
    }
    if app.takes.is_busy() {
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
    projection::sync(app);
}

pub fn show_window(app: &mut EditorApp, ctx: &egui::Context) {
    if !app.takes.open || app.is_recorder_open() {
        return;
    }
    if app.takes.preview.is_some() {
        show_preview(app, ctx);
        return;
    }
    let actions = panel::show(ctx, &app.takes.view, &mut app.takes.form);
    if actions.needs_cjk {
        app.fonts.ensure_cjk(ctx, app.settings.effective_language());
    }
    if actions.form_changed {
        app.takes.form.reviewed = false;
        app.takes.dirty_declarations = true;
        app.takes.sequence = None;
    }
    #[cfg(test)]
    if !actions.commands.is_empty() {
        eprintln!("TAKE_PANEL_COMMANDS {:?}", actions.commands);
    }
    for action in actions.commands {
        actions::execute(app, ctx, action);
    }
    show_preview(app, ctx);
    show_pending_resolution(app, ctx);
}

fn show_preview(app: &mut EditorApp, ctx: &egui::Context) {
    let Some(preview) = &mut app.takes.preview else {
        return;
    };
    let mut close = false;
    let response =
        egui::Modal::new(egui::Id::new("take_outgoing_preview")).show_mirrored(ctx, |ui| {
            ui.set_width(640.0_f32.min((ctx.content_rect().width() - 40.0).max(260.0)));
            ui.heading(ct_i18n::tr("take-session-preview"));
            close = ui.button(ct_i18n::tr("batch-close")).clicked();
            preview.request_size(640, 360);
            if let Some(texture) = preview.texture() {
                ui.add(
                    egui::Image::from_texture(texture)
                        .max_width(ui.available_width())
                        .max_height(360.0),
                );
            } else {
                ui.spinner();
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(ct_i18n::tr("scene-package-play")).clicked() {
                    preview.play();
                }
                if ui.button(ct_i18n::tr("scene-package-pause")).clicked() {
                    preview.pause();
                }
                if ui
                    .button(ct_i18n::tr(if preview.sound_enabled() {
                        "scene-package-silent"
                    } else {
                        "scene-package-sound"
                    }))
                    .clicked()
                {
                    if preview.sound_enabled() {
                        preview.disable_sound();
                    } else {
                        preview.enable_sound(ctx);
                    }
                }
            });
            let mut seconds = preview.position().as_seconds();
            if ui
                .add(egui::Slider::new(
                    &mut seconds,
                    0.0..=preview.duration().as_seconds(),
                ))
                .changed()
            {
                preview.seek(Time::from_seconds(seconds));
            }
            if let Some(error) = preview.error() {
                ui.label(format!("{error:?}"));
            }
        });
    #[cfg(test)]
    if close {
        eprintln!("TAKE_PREVIEW_EXPLICIT_CLOSE");
    }
    if close || (response.is_top_modal && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
        app.takes.preview = None;
    }
}

fn show_pending_resolution(app: &mut EditorApp, ctx: &egui::Context) {
    if app.takes.is_busy() {
        return;
    }
    let Some(pending) = app.takes.state().and_then(|s| s.pending.as_ref()) else {
        return;
    };
    let id = pending.id.clone();
    let rows = pending
        .plan
        .items
        .iter()
        .map(|i| (i.input.take_id.clone(), i.version))
        .collect::<Vec<_>>();
    let mut resolve = false;
    let mut close = false;
    egui::Modal::new(egui::Id::new("take_pending_recovery")).show_mirrored(ctx, |ui| {
        ui.set_width(600.0_f32.min((ctx.content_rect().width() - 40.0).max(260.0)));
        ui.heading(ct_i18n::tr("take-session-pending-title"));
        ui.label(ct_i18n::tr("take-session-pending-note"));
        ui.checkbox(
            &mut app.takes.recovery_ack,
            ct_i18n::tr("take-session-pending-ack"),
        );
        ui.horizontal_wrapped(|ui| {
            resolve = ui
                .add_enabled(
                    app.takes.recovery_ack,
                    egui::Button::new(ct_i18n::tr("take-session-pending-keep")),
                )
                .clicked();
            close = ui.button(ct_i18n::tr("batch-close")).clicked();
        });
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for (take, version) in &rows {
                    ui.label(format!("{take} Â· v{version}"));
                }
            });
    });
    if resolve
        && app.takes.recovery_ack
        && let Some(session) = &mut app.takes.session
    {
        let outcome=session::PublicationOutcome::AssumedPublished{explanation:"Explicit acknowledged conservative recovery; output publication could not be proved or excluded.".into()};
        if let Err(e) = session.finish_publication(&id, outcome) {
            app.takes.error(e);
        }
        app.takes.recovery_ack = false;
        app.takes.sequence = None;
    }
    if close {
        app.takes.open = false;
        app.takes.recovery_ack = false;
    }
}

pub(crate) fn saving_owned_workspace(app: &EditorApp, path: &std::path::Path) -> bool {
    app.takes
        .workspace
        .as_ref()
        .is_some_and(|w| w.owns(app) && w.path == path)
}
