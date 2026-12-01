//! Human-approved, video-only recording authority. The native recorder retains
//! all capture, startup, finalization and recovery ownership.
use std::{
    cell::{Cell, RefCell},
    fs, io,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use ct_capture::region::{Monitor, Selection};
use egui::Context;

use crate::{EditorApp, scoped_editor::EditorOwner, ui::recorder};

use super::{
    input_grants::windows::pin_directories,
    inputs::Stamp,
    protocol::{Code, Failure, Outcome, RecordingState, U64},
    session::automation_mutation_ready,
};

pub(crate) struct Folder {
    pub path: PathBuf,
    identity: same_file::Handle,
    _pins: Vec<fs::File>,
}

impl Folder {
    fn open(path: PathBuf) -> io::Result<Self> {
        let pins = pin_directories(&path)?;
        let identity = same_file::Handle::from_path(&path)?;
        Ok(Self {
            path,
            identity,
            _pins: pins,
        })
    }

    pub(crate) fn validate(&self) -> io::Result<()> {
        if same_file::Handle::from_path(&self.path)? != self.identity {
            return Err(io::Error::other("the approved recording folder changed"));
        }
        Ok(())
    }
}

struct TakeState {
    id: u64,
    document: u64,
    editor: EditorOwner,
    epoch: u64,
    focus: Vec<ct_model::ClipId>,
    state: Cell<RecordingState>,
    folder: RefCell<Option<Arc<Folder>>>,
    guided: bool,
    start_clock: Option<fn() -> String>,
    started_at: RefCell<Option<String>>,
}

/// Shared by the requesting session, the actual recording bar and later the
/// managed import. The numeric address alone grants no authority over a take.
#[derive(Clone)]
pub(crate) struct Take(Rc<TakeState>);

impl Take {
    fn new(app: &EditorApp, id: u64, folder: Arc<Folder>) -> Self {
        Self(Rc::new(TakeState {
            id,
            document: app.doc.instance_id(),
            editor: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            focus: app.doc.editor.path().to_vec(),
            state: Cell::new(RecordingState::Queued),
            folder: RefCell::new(Some(folder)),
            guided: false,
            start_clock: None,
            started_at: RefCell::new(None),
        }))
    }

    /// An explicit local guide action, not an automation grant. It reuses the
    /// actual take's startup/finalizer/managed-adoption custody and has no wire ID.
    pub(crate) fn new_guided(
        app: &EditorApp,
        folder: PathBuf,
        clock: fn() -> String,
    ) -> io::Result<Self> {
        let mut take = Self::new(app, 0, Arc::new(Folder::open(folder)?));
        let inner = Rc::get_mut(&mut take.0).expect("fresh unique take owner");
        inner.guided = true;
        inner.start_clock = Some(clock);
        Ok(take)
    }

    pub(crate) fn is_guided(&self) -> bool {
        self.0.guided
    }
    pub(crate) fn state(&self) -> RecordingState {
        self.0.state.get()
    }
    pub(crate) fn started_at(&self) -> Option<String> {
        self.0.started_at.borrow().clone()
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn belongs_to(&self, app: &EditorApp) -> bool {
        self.belongs_to_document(&app.doc)
    }

    pub(crate) fn belongs_to_document(&self, doc: &crate::document::Document) -> bool {
        self.0.document == doc.instance_id()
            && self.0.editor == doc.editor.owner()
            && self.0.epoch == doc.editor.identity_epoch()
            && self.0.focus == doc.editor.path()
    }

    pub(crate) fn folder(&self) -> Option<Arc<Folder>> {
        self.0.folder.borrow().clone()
    }

    pub(crate) fn set(&self, state: RecordingState) {
        if terminal(self.0.state.get()) {
            return;
        }
        if state == RecordingState::Starting
            && self.0.started_at.borrow().is_none()
            && let Some(clock) = self.0.start_clock
        {
            *self.0.started_at.borrow_mut() = Some(clock());
        }
        self.0.state.set(state);
        if terminal(state) {
            self.0.folder.borrow_mut().take();
        }
    }

    pub(crate) fn finish_import(&self, checkpointed: bool) {
        self.set(if checkpointed {
            RecordingState::Completed
        } else {
            RecordingState::Recoverable
        });
    }

    fn outcome(&self) -> Outcome {
        Outcome::Recording {
            recording: U64(self.0.id),
            state: self.0.state.get(),
        }
    }
}

fn terminal(state: RecordingState) -> bool {
    matches!(
        state,
        RecordingState::Completed
            | RecordingState::Failed
            | RecordingState::Recoverable
            | RecordingState::Cancelled
    )
}

struct Draft {
    stamp: Stamp,
    selection: Option<Selection>,
    folder: Option<Arc<Folder>>,
}

#[derive(Default)]
pub(super) struct Access {
    draft: Option<Draft>,
    region_picker: Option<Stamp>,
    approved: Option<u64>,
    take: Option<Take>,
    #[cfg(test)]
    pub(super) fixture: Option<(Vec<Monitor>, recorder::ApprovedStarter)>,
}

impl Access {
    pub fn busy(&self) -> bool {
        self.take
            .as_ref()
            .is_some_and(|take| !terminal(take.0.state.get()))
    }

    pub fn grant(&self) -> Option<U64> {
        self.approved.map(U64)
    }

    pub fn state(&self) -> Option<RecordingState> {
        self.take.as_ref().map(|take| take.0.state.get())
    }

    pub fn region_label(&self) -> Option<String> {
        let selection = self.draft.as_ref()?.selection.as_ref()?;
        let [x, y, width, height] = selection.rect();
        Some(format!(
            "{} · {width} × {height} px · ({x}, {y})",
            selection.monitor().id
        ))
    }

    pub fn directory_label(&self) -> Option<String> {
        Some(
            self.draft
                .as_ref()?
                .folder
                .as_ref()?
                .path
                .display()
                .to_string(),
        )
    }

    #[cfg(test)]
    pub fn select_fixture(&mut self, app: &EditorApp, selection: Selection) {
        self.draft_for(app).selection = Some(selection);
    }

    fn draft_for(&mut self, app: &EditorApp) -> &mut Draft {
        self.approved = None;
        if self
            .draft
            .as_ref()
            .is_none_or(|draft| !draft.stamp.matches(app))
        {
            self.draft = Some(Draft {
                stamp: Stamp::capture(app),
                selection: None,
                folder: None,
            });
        }
        self.draft.as_mut().expect("set above")
    }

    pub fn choose_region(&mut self, app: &mut EditorApp, ctx: &Context) -> Result<(), Failure> {
        let monitor = app
            .window_handle
            .and_then(ct_capture::win::window_monitor)
            .ok_or_else(|| Failure::new(Code::NotFound, "no display for the editor window"))?;
        let rect = monitor.preset([1280, 720]).map_err(invalid)?.rect();
        app.state
            .recorder_region
            .open(ctx, monitor, rect, app.window_handle)
            .map_err(invalid)?;
        self.draft_for(app).selection = None;
        self.region_picker = Some(Stamp::capture(app));
        app.player.pause();
        Ok(())
    }

    /// An overlay result can only update the same authority that opened it.
    pub fn finish_region(&mut self, app: &EditorApp, selection: Option<Selection>) {
        if let Some(stamp) = self.region_picker.take()
            && stamp.matches(app)
            && let Some(selection) = selection
        {
            self.draft_for(app).selection = Some(selection);
        }
    }

    pub fn choose_directory(&mut self, app: &EditorApp, path: PathBuf) -> Result<(), Failure> {
        let folder = Folder::open(path).map_err(invalid)?;
        self.draft_for(app).folder = Some(Arc::new(folder));
        Ok(())
    }

    pub fn approve(&mut self, app: &EditorApp, id: u64) -> Result<(), Failure> {
        let draft = self
            .draft
            .as_ref()
            .filter(|draft| draft.stamp.matches(app))
            .ok_or_else(stale)?;
        if draft.selection.is_none() || draft.folder.is_none() {
            return Err(Failure::new(
                Code::InvalidRequest,
                "choose a region and an output folder",
            ));
        }
        self.approved = Some(id);
        Ok(())
    }

    pub fn clear_approval(&mut self) {
        self.approved = None;
        self.draft = None;
    }

    pub fn revoke(&mut self) {
        self.clear_approval();
    }

    pub fn retire(&mut self, app: &mut EditorApp, ctx: &Context) {
        if self.region_picker.take().is_some() && app.state.recorder_dialog.is_none() {
            app.state.recorder_region.cancel(ctx);
        }
        if let Some(take) = &self.take
            && !terminal(take.0.state.get())
        {
            recorder::stop_approved(app, ctx, take);
        }
    }

    pub fn start(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        grant: u64,
        id: u64,
    ) -> Result<Outcome, Failure> {
        if self.approved != Some(grant) {
            return Err(Failure::new(
                Code::NotFound,
                "the one-shot grant is absent or consumed",
            ));
        }
        ready(app)?;
        if ctx.egui_wants_keyboard_input() || ctx.input(|i| i.viewport().visible() == Some(false)) {
            return Err(Failure::new(
                Code::Busy,
                "show the editor and finish keyboard input before recording",
            ));
        }
        if self.busy() {
            return Err(Failure::new(Code::Busy, "an approved take is still owned"));
        }
        let draft = self
            .draft
            .as_ref()
            .filter(|draft| draft.stamp.matches(app))
            .ok_or_else(stale)?;
        let selection = draft.selection.as_ref().expect("approved region");
        let folder = draft.folder.as_ref().expect("approved folder");
        folder.validate().map_err(invalid)?;
        #[cfg(test)]
        let displays = self
            .fixture
            .as_ref()
            .map_or_else(displays, |(displays, _)| displays.clone());
        #[cfg(not(test))]
        let displays = displays();
        selection.revalidate(&displays).map_err(invalid)?;
        let take = Take::new(app, id, Arc::clone(folder));
        let settings = ct_capture::RecordingSettings {
            source: ct_capture::CaptureSource::SelectedRegion(selection.clone()),
            fps: 30,
            microphone: None,
            system_audio: false,
            keystrokes: false,
            hardware_encoding: false,
            webcam: None,
            output: recorder::new_recording_path(&folder.path),
        };
        self.approved = None;
        self.draft = None;
        self.take = Some(take.clone());
        #[cfg(test)]
        let starter = self.fixture.take().map(|(_, starter)| starter);
        #[cfg(not(test))]
        let starter = None;
        if !recorder::begin_approved(ctx, app, settings, take.clone(), starter) {
            take.set(RecordingState::Failed);
        }
        Ok(take.outcome())
    }

    fn addressed(&self, id: u64) -> Result<&Take, Failure> {
        self.take
            .as_ref()
            .filter(|take| take.0.id == id)
            .ok_or_else(|| Failure::new(Code::NotFound, "no such recording in this session"))
    }

    pub fn pause(
        &self,
        app: &mut EditorApp,
        ctx: &Context,
        id: u64,
        paused: bool,
    ) -> Result<Outcome, Failure> {
        let take = self.addressed(id)?;
        if !recorder::pause_approved(app, ctx, take, paused) {
            return Err(Failure::new(
                Code::Busy,
                "recording has no active pause state",
            ));
        }
        Ok(take.outcome())
    }

    pub fn stop(&self, app: &mut EditorApp, ctx: &Context, id: u64) -> Result<Outcome, Failure> {
        let take = self.addressed(id)?;
        if !terminal(take.0.state.get()) {
            recorder::stop_approved(app, ctx, take);
        }
        Ok(take.outcome())
    }

    pub fn status(&self, id: u64) -> Result<Outcome, Failure> {
        Ok(self.addressed(id)?.outcome())
    }
}

fn displays() -> Vec<Monitor> {
    ct_capture::win::monitors()
        .iter()
        .map(ct_capture::win::MonitorInfo::geometry)
        .collect()
}

pub(super) fn ready(app: &EditorApp) -> Result<(), Failure> {
    automation_mutation_ready(app)?;
    if app.is_recorder_open()
        || app.recording_recovery_open()
        || app.state.image_sequence.is_open()
        || app.state.project_format.is_open()
        || app.state.track_settings.is_some()
        || app.screenshot_tutorial.is_open()
        || app.recording_registry().is_none()
    {
        return Err(Failure::new(
            Code::Busy,
            "recording setup or recovery is unavailable",
        ));
    }
    Ok(())
}

fn stale() -> Failure {
    Failure::new(
        Code::StaleDocument,
        "the recording approval needs a current document",
    )
}

fn invalid(error: impl std::fmt::Display) -> Failure {
    Failure::new(Code::InvalidRequest, &error.to_string())
}
