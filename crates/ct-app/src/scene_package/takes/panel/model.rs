//! Passive projections only; the controller remains the authority for every action.
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub(crate) struct ViewModel {
    pub session: Option<SessionView>,
    pub guide: Option<GuideView>,
    pub workspace: Option<WorkspaceView>,
    pub selected_take: Option<String>,
    pub permissions: Permissions,
    /// Already localized controller status; still displayed as literal data.
    pub status: Option<String>,
    pub modal: ModalView,
}
#[derive(Clone, Debug)]
pub(crate) struct SessionView {
    pub id: String,
    pub folder: PathBuf,
    pub takes: Vec<TakeView>,
}
#[derive(Clone, Debug)]
pub(crate) struct GuideView {
    pub package_id: String,
    pub project_ref: String,
    pub revision: String,
    pub format: Format,
    pub shots: Vec<ShotView>,
    pub selected_shot: Option<String>,
}
#[derive(Clone, Debug)]
pub(crate) struct ShotView {
    pub id: String,
    pub revision: String,
    pub title: String,
    pub scene: Option<String>,
    pub instruction: String,
    pub narration: Option<String>,
    pub target_flicks: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Format {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub sample_rate: u32,
}
#[derive(Clone, Debug)]
pub(crate) struct WorkspaceView {
    pub shot_id: String,
    pub shot_revision: String,
    pub format: Format,
}
#[derive(Clone, Debug)]
pub(crate) struct TakeView {
    pub id: String,
    pub shot_id: String,
    pub shot_revision: String,
    pub number: u64,
    pub recorded_at: Option<String>,
    pub format: Format,
    pub state: TakeState,
    pub binding: BindingState,
    pub preferred: bool,
    pub can_open: bool,
    pub can_change_state: bool,
    pub can_rerender: bool,
    pub can_recover: bool,
    /// Enables explicit confirmation of the owned saved recovery; worker verification still precedes completion.
    pub can_confirm_recovery: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TakeState {
    Kept,
    Discarded,
    Finalizing,
    RecoveryRequired,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BindingState {
    Current,
    Revised,
    Removed,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Permissions {
    pub create_session: bool,
    pub open_session: bool,
    pub select: bool,
    pub new_workspace: bool,
    pub record_setup: bool,
    pub update_guide: bool,
    pub prepare: bool,
    pub review: bool,
}
#[derive(Clone, Debug, Default)]
pub(crate) enum ModalView {
    #[default]
    None,
    Busy {
        stage: JobStage,
        progress: Option<Progress>,
        cancellable: bool,
    },
    Review(OutgoingReview),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JobStage {
    Opening,
    Preparing,
    Verifying,
    Publishing,
    Retiring,
}
#[derive(Clone, Debug)]
pub(crate) struct Progress {
    pub done: u64,
    pub total: u64,
}
#[derive(Clone, Debug)]
pub(crate) struct OutgoingReview {
    /// Stable candidate identity. Changing it resets the controller's reviewed flag.
    pub id: u64,
    pub based_on_package: String,
    pub project_ref: String,
    pub revision: String,
    pub takes: Vec<OutgoingTake>,
    pub can_confirm: bool,
    pub warning: Option<String>,
    /// Why the declarations cannot be written as they stand; confirmation waits.
    pub declaration_error: Option<String>,
}
#[derive(Clone, Debug)]
pub(crate) struct OutgoingTake {
    pub synthetic_reasons: Vec<String>,
    pub take: TakeView,
    pub version: u64,
    pub duration_flicks: u64,
    pub bytes: u64,
    pub sha256: String,
    pub content_hash: String,
    pub reuse: Reuse,
    pub files: Vec<InventoryFile>,
    pub can_preview: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reuse {
    Stored,
    NewlyRendered,
}
#[derive(Clone, Debug)]
pub(crate) struct InventoryFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Actions {
    pub commands: Vec<Action>,
    pub form_changed: bool,
    pub needs_cjk: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    CreateSession,
    OpenSession,
    SelectShot(String),
    SelectTake(String),
    NewTakeWorkspace { shot_id: String },
    RecordSetup,
    OpenTake { id: String },
    SetKept { id: String, kept: bool },
    SetPreferred { id: String, preferred: bool },
    RerenderTake { id: String },
    RecoverTake { id: String },
    ConfirmRecovery { id: String },
    UpdateGuide,
    Prepare,
    Review,
    ChooseDestination,
    PreviewTake { id: String },
    Confirm,
    Cancel,
    CloseReview,
    CloseWindow,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExportForm {
    pub destination: Option<PathBuf>,
    pub language: String,
    pub redistributable: bool,
    pub license: String,
    pub rights_source: String,
    pub attribution: String,
    pub attach_license: bool,
    pub license_text: String,
    pub provenance: Provenance,
    pub declarer: String,
    pub synthetic_reason: String,
    pub reviewed: bool,
}
impl Default for ExportForm {
    fn default() -> Self {
        Self {
            destination: None,
            language: String::new(),
            redistributable: false,
            license: "undeclared".into(),
            rights_source: String::new(),
            attribution: String::new(),
            attach_license: false,
            license_text: String::new(),
            provenance: Provenance::Unknown,
            declarer: String::new(),
            synthetic_reason: String::new(),
            reviewed: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Provenance {
    Unknown,
    DeclaredNonSynthetic,
    Synthetic,
}
