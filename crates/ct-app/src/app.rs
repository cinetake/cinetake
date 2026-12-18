//! Application state and the per-frame update loop.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use ct_engine::TimelinePlayer;
use ct_i18n::Language;
use ct_model::timeline::DEFAULT_STILL_DURATION;
use ct_model::{
    Annotation, Clip, ClipId, ClipSource, ClipboardContent, EditError, EditResult, FrameRate,
    MediaId, MediaItem, MediaKind, Project, Time,
};
use eframe::egui_wgpu::RenderState;
use egui::{Context, ViewportCommand};

use crate::actions::Action;
use crate::canvas_render::CanvasRenderer;

use crate::document::Document;
use crate::fonts::FontState;
use crate::media_library::{MEDIA_EXTENSIONS, MediaLibrary};
use crate::preview::Preview;
use crate::scoped_editor::Gesture;
use crate::settings::{Settings, ThemeChoice};
use crate::ui;
use crate::ui::tools::Tool;

#[cfg(test)]
#[path = "app/auto_proxy_tests.rs"]
mod auto_proxy_tests;
mod automation_seek;
#[cfg(test)]
#[path = "app/background_mask_tests.rs"]
mod background_mask_tests;
#[cfg(test)]
#[path = "app/launch_file_tests.rs"]
mod launch_file_tests;
#[cfg(test)]
#[path = "app/media_id_adoption_tests.rs"]
mod media_id_adoption_tests;
mod navigation;
#[cfg(test)]
#[path = "app/navigation_tests.rs"]
mod navigation_tests;
#[cfg(test)]
#[path = "app/p4_import_stream_tests.rs"]
mod p4_import_stream_tests;
mod preview_proxies;
#[cfg(test)]
#[path = "app/project_time_navigation_tests.rs"]
mod project_time_navigation_tests;
#[cfg(test)]
#[path = "app/project_time_open_tests.rs"]
mod project_time_open_tests;
mod recording_import;
#[cfg(test)]
mod recovery_adoption_tests;
mod selection_actions;
#[cfg(test)]
#[path = "app/settings_instances_tests.rs"]
mod settings_instances_tests;
#[cfg(test)]
mod source_reload_tests;
#[cfg(all(test, windows))]
#[path = "app/unstorable_path_tests.rs"]
mod unstorable_path_tests;
#[cfg(test)]
#[path = "app/window_guard_tests.rs"]
mod window_guard_tests;
pub(crate) mod window_observation;

/// What to do once the user has answered the "unsaved changes" question.
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    NewProject,
    FromTemplate(Box<Project>),
    Open(Option<PathBuf>),
    OpenWithMedia {
        project: PathBuf,
        media: Vec<PathBuf>,
    },
    Quit,
}

/// A short notification shown over the canvas.
#[derive(Debug, Clone)]
pub struct Notice {
    pub text: String,
    pub is_error: bool,
    pub since: Instant,
}

/// Transient UI state (not persisted).
pub struct UiState {
    pub active_tool: Tool,
    pub palette: Option<ui::palette::PaletteState>,
    pub show_preferences: bool,
    pub preferences: crate::preferences::State,
    pub show_about: bool,
    pub(crate) update_check: crate::update_check::State,
    pub(crate) background_model: crate::background_model::State,
    pub canvas: ui::canvas::CanvasState,
    pub fullscreen_preview: ui::fullscreen_preview::State,
    pub recorder_region: ui::recorder_region::State,
    pub timeline: ui::timeline::TimelineState,
    pub markers: ui::markers::State,
    /// Uncommitted cue-local fade settings; never stored in a group tab.
    pub caption_fade: Option<ui::captions::fade_durations::Draft>,
    pub playhead: Time,
    /// A time the canvas shows instead of the playhead's while paused, e.g. the frame
    /// under a dragged clip edge; the playhead stays where it is.
    pub preview_time: Option<Time>,
    pub selected_media: Option<MediaId>,
    pub proxy_batch: ui::proxy_batch::State,
    pub media_browser: crate::media_browser::State,
    /// Selected timeline clips.
    pub selection: Vec<ClipId>,
    /// Track that receives pasted clips (last clicked track).
    pub focused_track: usize,
    pub clipboard: Option<ClipboardContent>,
    clipboard_scope: Option<(Vec<ClipId>, u64)>,
    /// Waiting for an answer to the unsaved-changes dialog.
    pub pending: Option<Pending>,
    /// Autosave files offered for recovery.
    pub recovery: Vec<PathBuf>,
    /// The next startup offer waits for a decision on the just-adopted document.
    defer_remaining_recovery: bool,
    pub(crate) recovery_offer: Option<(PathBuf, same_file::Handle)>,
    pub notice: Option<Notice>,
    pub export_dialog: Option<ui::export_dialog::ExportDialog>,
    pub export_run: Option<ui::export_dialog::ExportRun>,
    pub annotations: ui::annotations::AnnotationsState,
    pub transitions: ui::transitions::TransitionsState,
    pub zoom: ui::zoom_pan::ZoomState,
    pub camera: ui::camera::State,
    pub backgrounds: ui::backgrounds::BackgroundsState,
    pub speed: ui::speed::SpeedUiState,
    pub groups: ui::groups::GroupTabs,
    pub library: ui::library::LibraryState,
    pub project_theme: ui::project_theme::ThemeState,
    pub project_format: crate::project_format::FormatState,
    pub track_settings: Option<ui::track_settings::Draft>,
    pub media_replace: crate::media_replace::State,
    pub image_sequence: crate::image_sequence_import::State,
    pub project_package: ui::project_package::State,
    pub quick_layout: Option<ui::quick_layout::State>,
    pub batch_export: Option<ui::batch_export::State>,
    pub shortcuts: crate::shortcuts::ShortcutEditorState,
    /// Installed font families (loaded when a font list is first opened).
    pub font_families: Option<Vec<String>>,
    #[cfg(windows)]
    pub recorder_dialog: Option<ui::recorder::RecorderDialog>,
    pub narration: ui::narration::NarrationState,
    /// The open "Go to time" dialog.
    pub goto_time: Option<ui::goto_time::State>,
    /// Text for the system clipboard, handed over at the end of the frame.
    pub clipboard_text: Option<String>,
    queued: Vec<Action>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            active_tool: Tool::Media,
            palette: None,
            show_preferences: false,
            preferences: Default::default(),
            show_about: false,
            update_check: Default::default(),
            background_model: Default::default(),
            canvas: Default::default(),
            fullscreen_preview: Default::default(),
            recorder_region: Default::default(),
            timeline: Default::default(),
            markers: Default::default(),
            caption_fade: None,
            playhead: Time::ZERO,
            preview_time: None,
            selected_media: None,
            proxy_batch: Default::default(),
            media_browser: Default::default(),
            selection: Vec::new(),
            focused_track: 0,
            clipboard: None,
            clipboard_scope: None,
            pending: None,
            recovery: Vec::new(),
            defer_remaining_recovery: false,
            recovery_offer: None,
            notice: None,
            export_dialog: None,
            export_run: None,
            annotations: Default::default(),
            transitions: Default::default(),
            zoom: Default::default(),
            camera: Default::default(),
            backgrounds: Default::default(),
            speed: Default::default(),
            groups: Default::default(),
            library: Default::default(),
            project_theme: Default::default(),
            project_format: Default::default(),
            track_settings: None,
            media_replace: Default::default(),
            image_sequence: Default::default(),
            project_package: Default::default(),
            quick_layout: None,
            batch_export: None,
            shortcuts: Default::default(),
            font_families: None,
            #[cfg(windows)]
            recorder_dialog: None,
            narration: Default::default(),
            goto_time: None,
            clipboard_text: None,
            queued: Vec::new(),
        }
    }
}

impl UiState {
    /// Queues an action; actions run after the UI pass of the current frame.
    pub fn run(&mut self, action: Action) {
        self.queued.push(action);
    }
}

pub struct EditorApp {
    pub settings: Settings,
    /// Where settings are persisted; `None` keeps them in memory only (tests).
    settings_path: Option<PathBuf>,
    /// The settings as this instance last loaded or saved them: the base for
    /// keeping what another running instance saved since.
    saved_settings: Settings,
    pub state: UiState,
    pub doc: Document,
    pub media: MediaLibrary,
    pub filmstrips: crate::filmstrip::FilmstripCache,
    pub preview: Option<Preview>,
    /// Optional editing representations; project media and exports stay original.
    pub proxies: crate::proxies::Manager,
    /// Plays the timeline; also supplies the canvas frames while paused.
    pub player: TimelinePlayer,
    /// Editor revision the player last received.
    player_revision: u64,
    pub composition_levels: crate::composition_levels::CompositionLevels,
    pub silence_review: crate::silence_review::Review,
    pub transcription_review: crate::transcription_review::Review,
    pub(crate) mask_analysis: crate::mask_analysis::Analysis,
    pub alignment_review: crate::alignment_review::Review,
    pub timed_layout_review: crate::timed_layout_review::Review,
    pub screenshot_tutorial: crate::screenshot_tutorial::Review,
    pub custom_color: crate::custom_color::Review,
    pub training_review: crate::training_review::Review,
    pub scene_package: crate::scene_package::Review,
    pub shotlist: crate::scene_package::shotlist::Review,
    pub project_import: crate::scene_package::project::ImportReview,
    pub takes: crate::scene_package::takes::Review,
    pub automation: crate::automation::Runtime,
    /// GPU compositor for the canvas (`None` without a wgpu device).
    pub canvas_renderer: Option<CanvasRenderer>,
    /// Drawn annotations and cursor data for the canvas.
    pub scene_cache: ct_engine::scene_cache::SceneCache,
    pub(crate) properties_snapshot: ui::properties::snapshot::State,
    pub(crate) audio_stream_choice: ui::audio_stream::State,
    /// In-progress interactive clip edit (dragging a value or a canvas handle).
    live_edit: Option<LiveEdit>,
    /// Whether a pointer button was held at the start of this frame (an open live edit
    /// then belongs to a drag).
    pointer_down: bool,
    pub fonts: FontState,
    applied_language: Language,
    window_title: String,
    /// Set once the user confirmed quitting (see [`EditorApp::quit_confirmed`]).
    allow_close: bool,
    /// The document instance and edit revision quitting was confirmed for.
    quit_confirmed_for: (u64, u64),
    /// Closing waits until the background work it cancelled has ended; another
    /// close request meanwhile closes at once.
    close_when_idle: bool,
    /// A close request came while the window was minimized and brought it back
    /// (see [`EditorApp::close_hidden`]); its next shown frame closes again.
    close_after_restore: bool,
    /// Native window handle (HWND on Windows), once known.
    pub window_handle: Option<usize>,
    /// Backend root geometry sampled before egui applies pending UI zoom.
    pub(crate) window_observation: window_observation::State,
    /// Active recording; the window shows the recording bar instead of the editor.
    #[cfg(windows)]
    pub recording: Option<ui::recorder::RecordingSession>,
    /// Finished recordings being probed.
    pending_recordings: Vec<PendingRecording>,
    /// Files named on the command line (an associated `.scenepkg` opened from the
    /// shell, say). They are taken like a drop once no dialog owns the window.
    launch_files: Vec<PathBuf>,
    /// Application-wide recovery survives switching projects. Tests configure temp paths.
    pub recording_recovery: Option<crate::recording_recovery::State>,
    pub recording_checkpoint_dir: Option<PathBuf>,
    pending_recovery_import: Option<ct_capture::recovery::PublishedRecording>,
}

/// An interactive edit in progress: the undo step it becomes, and whose it is.
struct LiveEdit {
    gesture: Gesture,
    /// The control of an edit that starts every change from the project as it was
    /// before ([`EditorApp::edit_project_live_from_start`]); `None` for edits that
    /// change the project as it is.
    from_start: Option<egui::Id>,
}

/// A finished recording whose files are being probed. It is placed on the timeline once
/// the screen recording is in the project and its webcam file is too (or failed).
struct PendingRecording {
    path: PathBuf,
    cursor: PathBuf,
    webcam: Option<PathBuf>,
    /// The screen recording, once added to the project.
    screen: Option<MediaId>,
    /// The webcam file, once added to the project.
    camera: Option<MediaId>,
    managed: Option<ct_capture::recovery::PublishedRecording>,
    #[cfg(windows)]
    take: Option<crate::automation::recording::Take>,
    /// Managed imports and their placement form one undo command.
    staged: Vec<MediaItem>,
}

impl EditorApp {
    pub fn new(
        ctx: &Context,
        settings: Settings,
        settings_path: Option<PathBuf>,
        gpu: Option<RenderState>,
    ) -> Self {
        Self::new_with_audio(ctx, settings, settings_path, gpu, || {
            ct_audio::open_default_output()
                .map_err(|e| log::warn!("timeline playback without sound: {e}"))
                .ok()
        })
    }

    /// Creates an editor without opening a playback device, for embedded or
    /// offscreen workflows. Composition analysis remains available.
    pub fn new_without_playback(
        ctx: &Context,
        settings: Settings,
        settings_path: Option<PathBuf>,
        gpu: Option<RenderState>,
    ) -> Self {
        let mut app = Self::new_with_audio(ctx, settings, settings_path, gpu, || None);
        app.alignment_review.disable_native_output();
        app
    }

    pub(crate) fn new_with_audio(
        ctx: &Context,
        settings: Settings,
        settings_path: Option<PathBuf>,
        gpu: Option<RenderState>,
        open_audio: impl FnOnce() -> Option<(ct_audio::AudioOutput, ct_audio::AudioSink)>,
    ) -> Self {
        let language = settings.effective_language();
        ct_i18n::set_language(language);
        crate::theme::apply(ctx, settings.theme);
        let fonts = FontState::install(ctx, language);
        #[cfg(windows)]
        ui::recorder::restore_commands::install(ctx);
        let doc = Document::new(Project::default(), None);
        let audio = open_audio();
        let repaint_ctx = ctx.clone();
        let player = TimelinePlayer::new(Arc::new(doc.project().clone()), audio, move || {
            repaint_ctx.request_repaint()
        });
        let cache = crate::preferences::cache_config(&settings, settings_path.is_some());
        let mut filmstrips = crate::filmstrip::FilmstripCache::new(ctx);
        filmstrips.set_enabled(settings.performance.filmstrips);
        let recovery_root = settings_path
            .as_ref()
            .and_then(|_| crate::settings::app_dirs());
        let recording_recovery = recovery_root.as_ref().map(|dirs| {
            crate::recording_recovery::State::new(ct_capture::recovery::Registry::new(
                dirs.data_local_dir().join("recordings"),
            ))
        });
        let recording_checkpoint_dir =
            recovery_root.map(|dirs| dirs.data_local_dir().join("autosave"));
        let mut state = UiState::default();
        state.timeline.snapping = settings.snapping;
        Self {
            saved_settings: settings.clone(),
            settings,
            settings_path,
            state,
            doc,
            media: MediaLibrary::new_with_cache(ctx, cache),
            filmstrips,
            preview: None,
            proxies: Default::default(),
            player,
            player_revision: 0,
            composition_levels: crate::composition_levels::CompositionLevels::new(ctx),
            silence_review: crate::silence_review::Review::new(ctx),
            transcription_review: crate::transcription_review::Review::new(ctx),
            mask_analysis: Default::default(),
            alignment_review: crate::alignment_review::Review::new(ctx),
            timed_layout_review: Default::default(),
            screenshot_tutorial: Default::default(),
            custom_color: Default::default(),
            training_review: Default::default(),
            scene_package: Default::default(),
            shotlist: Default::default(),
            project_import: Default::default(),
            takes: Default::default(),
            automation: Default::default(),
            canvas_renderer: gpu.map(CanvasRenderer::new),
            scene_cache: Default::default(),
            properties_snapshot: Default::default(),
            audio_stream_choice: Default::default(),
            live_edit: None,
            pointer_down: false,
            fonts,
            applied_language: language,
            window_title: String::new(),
            allow_close: false,
            quit_confirmed_for: (0, 0),
            close_when_idle: false,
            close_after_restore: false,
            window_handle: None,
            window_observation: Default::default(),
            #[cfg(windows)]
            recording: None,
            pending_recordings: Vec::new(),
            launch_files: Vec::new(),
            recording_recovery,
            recording_checkpoint_dir,
            pending_recovery_import: None,
        }
    }

    /// Offers autosave files from a previous session (called by the binary at startup).
    pub fn check_recovery(&mut self, ctx: &Context) {
        self.state.recovery = crate::document::recoverable_files();
        self.discover_recordings(ctx);
    }

    /// Later recovery offers wait until the current document can be replaced.
    pub(crate) fn can_offer_recovery(&self) -> bool {
        !self.state.recovery.is_empty()
            && !(self.state.defer_remaining_recovery && self.doc.is_dirty())
            && self.state.pending.is_none()
            && !self.is_placing_recording()
            && !self.is_placing_narration()
    }

    /// Saves the settings. Changes another running instance saved meanwhile are
    /// kept, unless this instance changed the same setting. Its favorites,
    /// shortcuts, recent projects and panels are taken over here too. Its
    /// preferences (language, theme, folders, recording, performance) only stay
    /// in the file: this window set up its fonts, theme, media cache and
    /// filmstrips from its own, and keeps them until its Preferences change them.
    pub fn save_settings(&mut self) {
        let Some(path) = &self.settings_path else {
            return;
        };
        match self.settings.save_merged(path, &self.saved_settings) {
            Ok(saved) => {
                // As this instance's base, its own preferences still let the next
                // save keep the other instance's values in the file.
                let kept = crate::preferences::Draft::from_settings(&self.settings).merge(&saved);
                self.settings.clone_from(&kept);
                self.saved_settings = kept;
            }
            Err(err) => log::error!("could not save settings to {}: {err}", path.display()),
        }
    }

    pub fn apply_preferences(&mut self, ctx: &Context) {
        self.state.preferences.apply(
            &self.settings,
            &self.saved_settings,
            self.settings_path.clone(),
            ctx,
        );
    }

    pub fn poll_preferences(&mut self, ctx: &Context) {
        let Some(result) = self.state.preferences.poll() else {
            return;
        };
        match result {
            Ok(applied) => {
                // A late recent-file/shortcut change must also reach the saved file.
                if self
                    .state
                    .preferences
                    .draft
                    .as_ref()
                    .is_some_and(|draft| draft.merge(&self.settings) != applied.requested)
                {
                    self.apply_preferences(ctx);
                    return;
                }
                // The saved settings also hold what another instance saved meanwhile.
                if self.settings_path.is_some() {
                    self.saved_settings.clone_from(&applied.saved);
                }
                self.settings = applied.saved;
                if !self.settings.performance.auto_preview_proxies {
                    // Switching the opt-in off drops waiting automatic work only.
                    self.proxies.discard_automatic();
                }
                let language = self.settings.effective_language();
                if language != self.applied_language {
                    ct_i18n::set_language(language);
                    self.fonts.on_language_changed(ctx, language);
                    self.applied_language = language;
                }
                crate::theme::apply(ctx, self.settings.theme);
                self.media.configure_cache(crate::preferences::cache_config(
                    &self.settings,
                    self.settings_path.is_some(),
                ));
                self.filmstrips
                    .set_enabled(self.settings.performance.filmstrips);
                self.state.preferences.cancel();
                self.state.show_preferences = false;
            }
            Err(error) => {
                self.state.preferences.error = Some(ct_i18n::tr!("prefs-save-error", error = error))
            }
        }
    }

    pub fn project(&self) -> &Project {
        self.doc.project()
    }

    /// The complete document, independent of the group currently being edited.
    pub fn root_project(&self) -> &Project {
        self.doc.root_project()
    }

    /// A local timeline view still belongs to every enclosing group track.
    pub fn is_focused_scope_locked(&self) -> bool {
        self.doc.editor.is_scope_locked()
    }

    pub fn frame_rate(&self) -> FrameRate {
        self.project().settings.frame_rate
    }

    pub fn canvas_size(&self) -> [u32; 2] {
        self.project().settings.canvas
    }

    pub fn timeline_end(&self) -> Time {
        self.project().timeline.end()
    }

    /// Whether an action can currently be executed. Actions whose feature is not
    /// built yet stay disabled so menus never offer dead entries.
    pub fn is_enabled(&self, action: Action) -> bool {
        self.is_enabled_for_selection(
            action,
            &self.state.selection,
            self.state.timeline.range,
            true,
        )
    }

    /// Context menus keep a clicked multi-selection, or target only the clicked clip.
    /// Evaluate that selection without changing the user's current selection or range.
    pub(crate) fn is_enabled_for_clip(&self, action: Action, id: ClipId) -> bool {
        let selected = self.clip_context_selection(id);
        self.is_enabled_for_selection(action, &selected, None, false)
    }

    pub(crate) fn clip_context_selection(&self, id: ClipId) -> Vec<ClipId> {
        let selected = if self.state.selection.contains(&id) {
            &self.state.selection[..]
        } else {
            std::slice::from_ref(&id)
        };
        self.project().timeline.edit_linked_ids(selected)
    }

    fn is_enabled_for_selection(
        &self,
        action: Action,
        selection: &[ClipId],
        range: Option<(Time, Time)>,
        envelope: bool,
    ) -> bool {
        if self.takes.is_reviewing()
            || self.shotlist.is_reviewing()
            || self.scene_package.is_open()
            || self.scene_package.is_busy()
        {
            return false;
        }
        if self.automation.is_busy()
            && matches!(
                action,
                Action::Export | Action::ExportFrame | Action::BatchExport
            )
        {
            return false;
        }
        #[cfg(windows)]
        if self.recording.is_some() {
            return false;
        }
        if self.state.recorder_region.owns_frame() {
            return false;
        }
        if self.recording_recovery_open() {
            return false;
        }
        if self.state.fullscreen_preview.owns_frame() && !ui::fullscreen_preview::permitted(action)
        {
            return false;
        }
        if self.is_focused_scope_locked() && changes_focused_scope(action) {
            return false;
        }
        if self.state.project_format.is_open()
            || self.state.proxy_batch.is_open()
            || self.state.track_settings.is_some()
            || self.state.timeline.ducking_editor.is_some()
            || self.state.image_sequence.is_open()
        {
            return false;
        }
        if self.state.canvas.cursor_edit.is_some() && changes_selected_content(action) {
            return false;
        }
        let timeline = &self.project().timeline;
        let has_selection = !selection.is_empty() || range.is_some();
        let deletes_point = envelope
            && action == Action::Delete
            && ui::timeline::audio::can_remove_selected_point(self);
        if !deletes_point
            && selection_actions::enabled(timeline, action, selection, range, self.state.playhead)
                == Some(false)
        {
            return false;
        }
        match action {
            Action::ImportSvg => crate::svg_artwork::enabled(self),
            Action::ImportLottie => crate::lottie_artwork::enabled(self),
            Action::CreateScreenshotTutorial => crate::screenshot_tutorial::enabled(self),
            Action::RecoverRecordings => {
                self.recording_recovery
                    .as_ref()
                    .is_some_and(|state| !state.is_busy())
                    && !self.is_recorder_open()
            }
            Action::FullscreenPreview => {
                self.state.fullscreen_preview.is_open() || ui::fullscreen_preview::can_open(self)
            }
            Action::NewProject
            | Action::OpenProject
            | Action::SaveProject
            | Action::SaveProjectAs
            | Action::ProjectTheme
            | Action::ProjectFormat
            | Action::ImportMedia
            | Action::ImportImageSequence
            | Action::CommandPalette
            | Action::Preferences
            | Action::ToggleTools
            | Action::ToggleProperties
            | Action::ToggleTheme
            | Action::TimelineZoomIn
            | Action::TimelineZoomOut
            | Action::TimelineZoomFit
            | Action::GotoStart
            | Action::GotoEnd
            | Action::PrevFrame
            | Action::NextFrame
            | Action::ManageMarkers
            | Action::AddTrack
            | Action::About
            | Action::Quit => true,
            Action::CheckForUpdates => cfg!(windows),
            Action::BackgroundRemovalModel => true,
            Action::PackProject | Action::UnpackProject => {
                !self.state.project_package.is_busy()
                    && self.state.batch_export.is_none()
                    && self.state.export_run.is_none()
            }
            Action::BatchExport => {
                self.state.export_run.is_none()
                    && self.state.export_dialog.is_none()
                    && !self.state.project_package.is_busy()
                    && !self.is_recorder_open()
            }
            // The history must not change under a drag: its next move would put the
            // undone state back, and its own undo step would then discard the redo.
            Action::Undo | Action::Redo if self.is_dragging_edit() => false,
            // An open live edit (e.g. typing) becomes an undo step once it is finished,
            // which leaves nothing to redo.
            Action::Undo => self.doc.editor.can_undo() || self.has_live_changes(),
            Action::Redo => self.doc.editor.can_redo() && !self.has_live_changes(),
            Action::Cut | Action::Copy | Action::Delete | Action::RippleDelete => has_selection,
            Action::Paste => self.state.clipboard.is_some(),
            Action::RemoveUnusedMedia => crate::media_browser::has_unused(self.root_project()),
            Action::AddClipMarker => ui::markers::can_add_clip(self),
            Action::AddMarker => !self.is_focused_scope_locked(),
            Action::TrackSettings => timeline.tracks.get(self.state.focused_track).is_some(),
            Action::Training => crate::training_review::can_open(self),
            Action::ExportScenePackage => crate::scene_package::can_open(self),
            Action::ImportShotlist => crate::scene_package::shotlist::can_open(self),
            Action::ImportProjectPackage => crate::scene_package::project::can_open(self),
            Action::GuidedTakes => crate::scene_package::takes::can_open(self),
            Action::LinkSelection => {
                ui::clip_links::can_link_ids(self, &timeline.edit_linked_ids(selection))
            }
            Action::UnlinkSelection => {
                ui::clip_links::can_unlink_ids(self, &timeline.edit_linked_ids(selection))
            }
            Action::Duplicate => {
                !selection.is_empty()
                    && timeline.edit_group_ids(selection).iter().all(|id| {
                        timeline
                            .find(*id)
                            .is_some_and(|at| !timeline.tracks[at.track].locked)
                    })
            }
            Action::Split => {
                !selection.is_empty() || !timeline.clips_at(self.state.playhead).is_empty()
            }
            Action::SelectAll => timeline.tracks.iter().any(|t| !t.clips.is_empty()),
            Action::PlayPause => true,
            Action::Export | Action::ExportFrame => {
                self.root_project().timeline.end() > Time::ZERO
                    && self.state.export_run.is_none()
                    && self.state.batch_export.is_none()
            }
            Action::GroupSelection => !selection.is_empty() && !self.is_dragging_edit(),
            Action::OpenGroup | Action::Ungroup => {
                matches!(selection, [id] if timeline.clip(*id).is_some_and(|clip| matches!(clip.source, ClipSource::Group(_))))
                    && !self.is_dragging_edit()
            }
            Action::Record | Action::SelectRecordingRegion => {
                cfg!(windows)
                    && self.state.export_run.is_none()
                    && self.state.batch_export.is_none()
            }
            Action::FreezeFrame => ui::speed::can_freeze(self),
            Action::HoldFirstFrame | Action::HoldLastFrame => selection
                .iter()
                .any(|id| timeline.clip(*id).is_some_and(Clip::can_hold_frame)),
            Action::SpeedUp | Action::SlowDown => {
                if range.is_some() {
                    ui::speed::commands::Command::RangeDouble.enabled(self)
                } else {
                    ui::speed::can_change_speed(self, false)
                }
            }
            Action::NormalSpeed => ui::speed::can_change_speed(self, true),
            Action::PrevEditPoint => self.jump_target(false, false).is_some(),
            Action::NextEditPoint => self.jump_target(false, true).is_some(),
            Action::PrevMarker => self.jump_target(true, false).is_some(),
            Action::NextMarker => self.jump_target(true, true).is_some(),
            Action::GoToTime => self.preview.is_none(),
            Action::MarkIn => self.range_after_mark_in().is_some(),
            Action::MarkOut => self.range_after_mark_out().is_some(),
            Action::LoopPlayback | Action::ToggleSnapping => true,
            Action::NudgeLeft => self.can_nudge(selection, -1),
            Action::NudgeRight => self.can_nudge(selection, 1),
        }
    }

    // ------------------------------------------------------------- editing

    /// Applies an undoable edit; failures are reported as a notice. An open live edit
    /// is finished first, so that it stays a separate undo step before this one.
    pub fn edit<T>(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut Project) -> EditResult<T>,
    ) -> Option<T> {
        self.finish_live_edit();
        match self.doc.editor.apply_edit(label, f) {
            Ok(value) => Some(value),
            Err(EditError::Nothing) => None,
            Err(err) => {
                self.notify_edit_error(&err);
                None
            }
        }
    }

    /// Applies a whole-project command even while editing a nested timeline.
    pub fn edit_root<T>(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut Project) -> EditResult<T>,
    ) -> Option<T> {
        self.finish_live_edit();
        match self.doc.editor.apply_root_edit(label, f) {
            Ok(value) => Some(value),
            Err(EditError::Nothing) => None,
            Err(err) => {
                self.notify_edit_error(&err);
                None
            }
        }
    }

    pub fn notify_edit_error(&mut self, err: &EditError) {
        let id = match err {
            EditError::ReplacedMedia(error) => crate::media_replace::error_key(*error),
            EditError::ClipboardMedia => "edit-error-clipboard-media",
            EditError::ClipboardMatte => "edit-error-clipboard-matte",
            EditError::Overlap => "edit-error-overlap",
            EditError::Locked => "edit-error-locked",
            EditError::SourceTooShort => "edit-error-source",
            EditError::SpeedOutOfRange => "edit-error-speed",
            EditError::UnsupportedGroup(reason) if reason.contains("nesting") => {
                "group-depth-limit"
            }
            EditError::UnsupportedGroup(_) => "group-unsupported",
            EditError::Camera(error) => ui::camera::error_key(error),
            _ => "edit-error-generic",
        };
        self.notify(ct_i18n::tr(id), true);
    }

    pub fn notify(&mut self, text: String, is_error: bool) {
        self.state.notice = Some(Notice {
            text,
            is_error,
            since: Instant::now(),
        });
    }

    /// Changes one clip interactively (dragging a value or a canvas handle, typing).
    /// `f` must set absolute values (computed from [`Self::clip_before_live_edit`] where
    /// needed), so that repeated calls during one interaction do not accumulate.
    /// All changes until [`EditorApp::finish_live_edit`] form one undo step.
    pub fn edit_clip_live(&mut self, label: &str, id: ClipId, f: impl FnOnce(&mut Clip)) {
        self.begin_live_edit(label, None);
        self.doc.editor.apply_untracked(|p| {
            if let Some(r) = p.timeline.find(id) {
                f(&mut p.timeline.tracks[r.track].clips[r.index]);
            }
        });
    }

    /// Opens a live edit of `from_start` (see [`LiveEdit::from_start`]) unless one is
    /// open already. An open edit of another control is finished first, so it keeps its
    /// changes as an undo step of its own (typing in one field, then in another one
    /// reached with the keyboard).
    fn begin_live_edit(&mut self, label: &str, from_start: Option<egui::Id>) {
        if self
            .live_edit
            .as_ref()
            .is_some_and(|edit| edit.from_start != from_start)
        {
            self.finish_live_edit();
        }
        if self.live_edit.is_none() {
            self.live_edit = Some(LiveEdit {
                gesture: self.doc.editor.begin_gesture(label),
                from_start,
            });
        }
    }

    /// Makes the undo steps recorded after step `since` (see
    /// [`ct_model::Editor::undo_id`]) a live edit again, so that they and the next live
    /// changes become one undo step labelled `label` (a click and the double-click it
    /// began).
    pub fn reopen_live_edit(&mut self, since: Option<u64>, label: &str) {
        self.finish_live_edit();
        self.live_edit = Some(LiveEdit {
            gesture: self.doc.editor.reopen_gesture(since, label),
            from_start: None,
        });
    }

    /// The clip as it was when the current live edit began (or as it is now).
    pub fn clip_before_live_edit(&self, id: ClipId) -> Option<&Clip> {
        match &self.live_edit {
            Some(edit) => edit.gesture.before().timeline.clip(id),
            None => self.project().timeline.clip(id),
        }
    }

    /// Original focused project for this control's live gesture. Another control's
    /// gesture must not supply stale values when keyboard focus changes fields.
    pub fn project_before_control_edit(&self, control: egui::Id) -> &Project {
        self.live_edit
            .as_ref()
            .filter(|edit| edit.from_start == Some(control))
            .map_or_else(|| self.project(), |edit| edit.gesture.before())
    }

    /// Like [`Self::edit_clip_live`] for any change of the project; errors leave the
    /// project unchanged.
    pub fn edit_project_live(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut Project) -> EditResult<()>,
    ) {
        self.begin_live_edit(label, None);
        let mut candidate = self.doc.project().clone();
        if f(&mut candidate).is_ok() {
            self.doc.editor.apply_untracked(|p| *p = candidate);
        }
    }

    /// Live editing of explicit whole-project metadata, retaining the focused tab.
    pub fn edit_root_project_live(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut Project) -> EditResult<()>,
    ) {
        self.begin_live_edit(label, None);
        let mut candidate = self.root_project().clone();
        if f(&mut candidate).is_ok() && candidate.timeline.validate().is_ok() {
            self.doc
                .editor
                .apply_root_untracked(|project| *project = candidate);
        }
    }

    /// Like [`Self::edit_project_live`], but `f` always starts from the project as it
    /// was when the live edit of `control` began, so the steps of one interaction
    /// never add up (a speed dragged away and back gives the clips back exactly).
    /// `Nothing` (no change from that project) puts it back; other errors keep the
    /// last step. The live edit belongs to `control`: an open one of another control
    /// is finished first, so that what it changed stays. The controls of different
    /// clips need different ids.
    pub fn edit_project_live_from_start(
        &mut self,
        control: egui::Id,
        label: &str,
        f: impl FnOnce(&mut Project) -> EditResult<()>,
    ) {
        self.begin_live_edit(label, Some(control));
        let Some(edit) = &self.live_edit else {
            return;
        };
        let mut candidate = edit.gesture.before().clone();
        match f(&mut candidate) {
            Ok(()) | Err(EditError::Nothing) => {
                if &candidate != self.doc.project() {
                    self.doc.editor.apply_untracked(|p| *p = candidate);
                }
            }
            Err(_) => {}
        }
    }

    /// Puts a transition of `kind` (with the drawer's length) on both edges of every
    /// selected, unlocked visual clip.
    pub fn add_transition_to_selection(&mut self, kind: ct_model::transition::TransitionKind) {
        let ids: Vec<ClipId> = self
            .state
            .selection
            .iter()
            .copied()
            .filter(|id| {
                let timeline = &self.project().timeline;
                timeline.find(*id).is_some_and(|at| {
                    let track = &timeline.tracks[at.track];
                    !track.locked && track.clips[at.index].source.has_video()
                })
            })
            .collect();
        if ids.is_empty() {
            self.notify(ct_i18n::tr("transitions-select-clips"), false);
            return;
        }
        let transition = self.state.transitions.transition(kind);
        self.edit("Add transition", |p| {
            for id in &ids {
                p.timeline
                    .set_transition(*id, ct_model::Edge::Start, Some(transition))?;
                p.timeline
                    .set_transition(*id, ct_model::Edge::End, Some(transition))?;
            }
            Ok(())
        });
    }

    /// Commits the current live edit as one undo step (if it changed anything).
    pub fn finish_live_edit(&mut self) {
        if let Some(edit) = self.live_edit.take() {
            self.doc.editor.end_gesture(edit.gesture);
        }
    }

    /// Whether a live edit is open and has changed the project.
    fn has_live_changes(&self) -> bool {
        self.live_edit
            .as_ref()
            .is_some_and(|edit| edit.gesture.before() != self.doc.project())
    }

    /// Whether any live edit is open, including an unchanged keyboard gesture.
    pub(crate) fn has_open_live_edit(&self) -> bool {
        self.live_edit.is_some()
    }

    /// Read-only ownership check for a control's explicitly captured gesture.
    pub(crate) fn is_control_live_edit(&self, control: egui::Id) -> bool {
        self.live_edit
            .as_ref()
            .is_some_and(|edit| edit.from_start == Some(control))
    }

    /// Whether a pointer drag is changing the project: a clip, trim or marker drag on
    /// the timeline, a drag on the canvas, or any other live edit while a button is held
    /// (a zoom frame, a dragged value). Such drags compute each move from the project
    /// as it was when they began, so tracked edits wait until they end.
    pub fn is_dragging_edit(&self) -> bool {
        self.state.timeline.is_dragging_edit()
            || self.state.markers.is_dragging()
            || ui::camera::is_dragging(self)
            || (self.pointer_down
                && (self.live_edit.is_some()
                    || self.state.canvas.drag.is_some()
                    || self.state.canvas.crop_drag.is_some()
                    || self.state.canvas.pan_drag.is_some()))
    }

    /// The time the canvas shows: the playhead's, or while paused a preview time (see
    /// [`UiState::preview_time`]).
    pub fn shown_time(&self) -> Time {
        match self.state.preview_time {
            Some(t) if !self.player.is_playing() => t,
            _ => self.state.playhead,
        }
    }

    /// Clip-relative time of the playhead, clamped into the clip.
    pub fn local_time(&self, clip: &Clip) -> Time {
        (self.state.playhead - clip.start).clamp(Time::ZERO, clip.duration - Time(1))
    }

    /// Removes deleted clips from the selection (after undo, delete, …).
    pub(crate) fn prune_selection(&mut self) {
        let previous_len = self.state.selection.len();
        let timeline = &self.doc.project().timeline;
        self.state
            .selection
            .retain(|id| timeline.find(*id).is_some());
        self.state.focused_track = self
            .state
            .focused_track
            .min(timeline.tracks.len().saturating_sub(1));
        if self.state.selection.len() != previous_len {
            ui::audio_stream::selection_changed(self);
            crate::transcription_review::selection_changed(self);
            crate::silence_review::selection_changed(self);
            crate::alignment_review::selection_changed(self);
            crate::timed_layout_review::selection_changed(self);
            crate::training_review::selection_changed(self);
            crate::scene_package::selection_changed(self);
            crate::scene_package::shotlist::selection_changed(self);
            crate::scene_package::takes::selection_changed(self);
            crate::screenshot_tutorial::selection_changed(self);
            crate::custom_color::selection_changed(self);
        }
    }

    /// A clip that shows `item` from its beginning, starting at `start`.
    pub fn clip_for_media(item: &MediaItem, start: Time) -> Clip {
        let is_image = item.info.kind() == Some(MediaKind::Image);
        let duration = if is_image || item.info.duration <= Time::ZERO {
            DEFAULT_STILL_DURATION
        } else {
            item.info.duration
        };
        Clip::new(
            start,
            duration,
            ClipSource::Media {
                media: item.id,
                video_stream: item.info.video.first().map(|v| v.index),
                audio_stream: item.info.audio.first().map(|a| a.index),
            },
            Time::ZERO,
            (!is_image && item.info.duration > Time::ZERO).then_some(item.info.duration),
        )
    }

    /// Places media on the timeline. When the spot is occupied the clip goes onto a
    /// new track above (like dropping onto a busy track).
    pub fn add_media_to_timeline(
        &mut self,
        media: MediaId,
        track: usize,
        start: Time,
    ) -> Option<ClipId> {
        let item = self.project().media(media)?.clone();
        if self
            .media
            .get(media)
            .is_some_and(|entry| entry.status == crate::media_library::EntryStatus::Analyzing)
        {
            self.notify(ct_i18n::tr("media-analyzing"), false);
            return None;
        }
        let drawings = self
            .media
            .get(media)
            .map(|entry| entry.recording_drawings.clone())
            .unwrap_or_default();
        if self.recording_metadata_failed(media) {
            return None;
        }
        let drawing_label = ct_i18n::tr("recording-part-drawings");
        let mut clip = Self::clip_for_media(&item, start.clamp_min(Time::ZERO));
        if clip.source.has_video() {
            clip.markers = self.recording_markers(media);
        }
        let was_empty = self.timeline_end() == Time::ZERO;
        let id = self.edit("Add media", |p| {
            let track = track.min(p.timeline.tracks.len().saturating_sub(1));
            if p.timeline.tracks.is_empty() {
                p.timeline.add_track(0);
            }
            let id = match p.timeline.insert_clip(track, clip.clone()) {
                Err(EditError::Overlap | EditError::Locked) => {
                    p.timeline.add_track(track + 1);
                    p.timeline.insert_clip(track + 1, clip)
                }
                other => other,
            }?;
            crate::recording_drawings::attach(p, id, &drawings, &drawing_label)?;
            Ok(id)
        })?;
        self.set_selection(vec![id]);
        if was_empty {
            self.state.timeline.request_fit();
        }
        Some(id)
    }

    fn recording_markers(&self, media: MediaId) -> Vec<ct_model::ClipMarker> {
        self.media
            .get(media)
            .into_iter()
            .flat_map(|entry| &entry.recording_markers)
            .enumerate()
            .map(|(index, marker)| ct_model::ClipMarker {
                id: ct_model::MarkerId(index as u64 + 1),
                source_time: marker.t,
                label: marker.label.clone(),
            })
            .collect()
    }

    pub fn open_preview(&mut self, ctx: &Context, id: MediaId) {
        if self.preview.as_ref().is_some_and(|p| p.media == id) {
            return;
        }
        self.preview = None;
        if let Some(entry) = self.media.get(id) {
            self.preview = Preview::open(entry, ctx);
        }
    }

    pub fn close_preview(&mut self) {
        self.preview = None;
    }

    /// Changes clip selection and revokes stale recognition authority without editing history.
    pub fn set_selection(&mut self, selection: Vec<ClipId>) {
        if self.state.selection != selection {
            ui::audio_stream::selection_changed(self);
            crate::transcription_review::selection_changed(self);
            crate::silence_review::selection_changed(self);
            crate::alignment_review::selection_changed(self);
            crate::timed_layout_review::selection_changed(self);
            crate::training_review::selection_changed(self);
            crate::scene_package::selection_changed(self);
            crate::scene_package::shotlist::selection_changed(self);
            crate::scene_package::takes::selection_changed(self);
            crate::screenshot_tutorial::selection_changed(self);
            crate::custom_color::selection_changed(self);
            self.state.selection = selection;
        }
    }

    pub fn clear_selection(&mut self) {
        ui::audio_stream::selection_changed(self);
        crate::transcription_review::selection_changed(self);
        if !self.state.selection.is_empty() {
            crate::silence_review::selection_changed(self);
        }
        crate::alignment_review::selection_changed(self);
        crate::timed_layout_review::selection_changed(self);
        crate::training_review::selection_changed(self);
        crate::scene_package::selection_changed(self);
        crate::scene_package::shotlist::selection_changed(self);
        crate::scene_package::takes::selection_changed(self);
        crate::screenshot_tutorial::selection_changed(self);
        crate::custom_color::selection_changed(self);
        self.finish_live_edit();
        self.state.selection.clear();
        self.state.timeline.range = None;
    }

    /// Removes a media item from the bin. Items used on the timeline are kept.
    pub fn remove_media(&mut self, id: MediaId) {
        if self.root_project().is_media_used(id) {
            self.notify(ct_i18n::tr("media-in-use"), true);
            return;
        }
        if self.preview.as_ref().is_some_and(|p| p.media == id) {
            self.preview = None;
        }
        if self.state.selected_media == Some(id) {
            self.state.selected_media = None;
        }
        if self.project().media(id).is_some() {
            self.edit_root("Remove media", |p| {
                p.retain_media_items(|m| m.id != id);
                Ok(())
            });
        } else {
            self.media.remove_failed(id);
        }
    }

    fn import_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title(Action::ImportMedia.label())
            .add_filter(ct_i18n::tr("dialog-filter-media"), MEDIA_EXTENSIONS)
            .add_filter(ct_i18n::tr("dialog-filter-all"), &["*"])
            .pick_files();
        if let Some(paths) = picked {
            self.import_files(paths);
        }
    }

    /// Adds files to the media bin and shows it.
    pub fn import_files(&mut self, paths: Vec<PathBuf>) {
        // A picker or drop can supply a path relative to the process. Give the
        // worker and the unsaved project the same source even after Save As.
        let paths: Vec<_> = paths
            .into_iter()
            .filter_map(|path| match std::path::absolute(&path) {
                Ok(path) => Some(path),
                Err(error) => {
                    log::warn!("could not resolve import path {}: {error}", path.display());
                    self.notify(ct_i18n::tr("media-failed"), true);
                    None
                }
            })
            .collect();
        self.prepare_media_import(&paths);
        if self.media.import(paths).is_empty() {
            return;
        }
        self.state.active_tool = Tool::Media;
        self.settings.show_tools = true;
    }

    fn prepare_media_import(&mut self, paths: &[PathBuf]) {
        let project = self.doc.root_project();
        self.media.observe_project(project);
        let owned: Vec<_> = project
            .media
            .iter()
            .chain(
                self.pending_recordings
                    .iter()
                    .flat_map(|recording| &recording.staged),
            )
            .map(|item| item.id)
            .collect();
        self.media.prepare_reimport(paths, &owned);
    }

    /// Takes files named on the command line like files dropped onto the window:
    /// a Scene Package opens its reader, a project file opens and other files are
    /// imported. Unlike a drop they wait while a dialog or recovery offer owns the
    /// window, so a double-clicked package is never lost behind a recovery offer.
    pub fn open_launch_files(&mut self, files: Vec<PathBuf>) {
        self.launch_files.extend(files);
    }

    /// Imports files dropped onto the window (project files are opened instead).
    /// A drop while a dialog, export or recovery offer owns the window is ignored,
    /// like a shortcut: a project drop would replace the document under it (and
    /// cancel a running export), and an import would be lost by a recovery.
    fn handle_dropped_files(&mut self, ctx: &Context) {
        if self.state.fullscreen_preview.owns_frame()
            || self.modal_owns_input()
            || self.state.proxy_batch.is_open()
        {
            return;
        }
        let mut dropped = std::mem::take(&mut self.launch_files);
        ctx.input(|i| {
            dropped.extend(i.raw.dropped_files.iter().map(|f| f.path().to_owned()));
        });
        if dropped.is_empty() {
            return;
        }
        // A Scene Package is read as what it is, by its kind, not probed as media.
        let dropped = crate::scene_package::project::take_dropped(self, ctx, dropped);
        let (projects, media): (Vec<_>, Vec<_>) = dropped
            .into_iter()
            .partition(|p| crate::document::is_project_file(p));
        if let Some(project) = projects.into_iter().next() {
            if media.is_empty() {
                self.request(Pending::Open(Some(project)));
            } else {
                self.request(Pending::OpenWithMedia { project, media });
            }
        } else if !media.is_empty() {
            self.import_files(media);
        }
    }

    /// Adds analyzed media to the project (one undo step per file). Recordings keep
    /// the cursor log the recorder named; other files get the cursor sidecar the
    /// media library found next to them.
    fn adopt_imported_media(&mut self) {
        // Files probed during a drag wait for its end: a timeline drag rebuilds the
        // project from its start on every move, which would drop them again.
        if self.is_dragging_edit() {
            return;
        }
        let ready = self.media.take_ready();
        if !ready.is_empty() {
            self.finish_live_edit();
        }
        for item in ready {
            // A narration is added and placed in one step.
            let Some(item) = ui::narration::adopt(self, item) else {
                continue;
            };
            let mut item = item;
            if let Some(recording) = self.pending_recordings.iter().find(|r| r.path == item.path)
                && recording.cursor.exists()
            {
                item.cursor = Some(recording.cursor.clone());
            }
            let (id, path) = (item.id, item.path.clone());
            let mut staged = false;
            let mut unmanaged = false;
            for recording in self.pending_recordings.iter_mut().filter(|recording| {
                recording.path == path || recording.webcam.as_ref() == Some(&path)
            }) {
                if recording.path == path {
                    recording.screen = Some(id);
                }
                if recording.webcam.as_ref() == Some(&path) {
                    recording.camera = Some(id);
                }
                if recording.managed.is_some() {
                    recording.staged.push(item.clone());
                    staged = true;
                } else {
                    unmanaged = true;
                }
            }
            if staged && !unmanaged {
                continue;
            }
            // Recorder files never get automatic proxies (see `queue_automatic_proxy`).
            let added = !unmanaged && self.root_project().media(id).is_none();
            let _ = self
                .doc
                .editor
                .apply("Import media", |p| -> Result<(), ()> {
                    if p.media(item.id).is_none() {
                        p.media.push(item);
                    }
                    Ok(())
                });
            if added {
                self.queue_automatic_proxy(id);
            }
        }
        self.place_pending_recordings();
    }

    /// Places the recordings whose files are all imported: the screen recording, and
    /// the webcam file unless it could not be read.
    fn place_pending_recordings(&mut self) {
        // Each recording gets its own layout decision, including when several
        // imports finish together or a document-close prompt is pending.
        if self.state.quick_layout.is_some() {
            return;
        }
        let mut i = 0;
        while i < self.pending_recordings.len() {
            let recording = &self.pending_recordings[i];
            // A project revision can refresh a previously imported bin entry
            // while the recording still owns an explicit, unsaved sidecar.
            if let Some(id) = recording.screen
                && recording
                    .managed
                    .as_ref()
                    .is_none_or(|take| take.cursor_path.is_some())
                && self
                    .media
                    .get(id)
                    .is_some_and(|entry| entry.cursor_path() != Some(&recording.cursor))
            {
                self.media.use_recording_cursor(id, &recording.cursor);
            }
            let screen_settled = recording.screen.is_some_and(|id| {
                self.media.get(id).is_none_or(|entry| {
                    entry.status != crate::media_library::EntryStatus::Analyzing
                })
            });
            let webcam_settled = recording.webcam.as_ref().is_none_or(|webcam| {
                !self.media.entries().iter().any(|e| {
                    recording.camera.map_or(e.path == *webcam, |id| e.id == id)
                        && e.status == crate::media_library::EntryStatus::Analyzing
                })
            });
            match recording.screen {
                Some(screen) if webcam_settled && screen_settled => {
                    let recording = self.pending_recordings.remove(i);
                    let camera = recording.camera.filter(|id| {
                        self.media.get(*id).is_none_or(|e| {
                            !matches!(e.status, crate::media_library::EntryStatus::Failed(_))
                        })
                    });
                    let placed = self.place_recording_items(screen, camera, recording.staged);
                    if let Some(managed) = recording.managed {
                        let checkpointed = if placed {
                            self.checkpoint_recording(managed)
                        } else {
                            self.notify(ct_i18n::tr("recording-handoff-not-placed"), true);
                            false
                        };
                        #[cfg(windows)]
                        if let Some(take) = recording.take {
                            take.finish_import(checkpointed);
                        }
                        #[cfg(not(windows))]
                        let _ = checkpointed;
                    }
                    break;
                }
                _ => i += 1,
            }
        }
    }

    /// Adds an annotation clip of the default still length at `start`. Without a track
    /// it goes onto the track above everything shown at that time (a new one if needed).
    /// Input is a portable preset: a saved track source becomes explicitly Unbound.
    /// Assigning a source to an existing local clip is a separate model edit.
    pub fn add_annotation(
        &mut self,
        mut annotation: Annotation,
        track: Option<usize>,
        start: Time,
    ) -> Option<ClipId> {
        // Presets and drag payloads carry no proof of a local source namespace.
        if !annotation.audio_source.is_composition() {
            annotation.audio_source = ct_model::annotation::AudioVisualizerSource::Unbound;
        }
        self.project().theme_annotation(&mut annotation);
        let start = start.clamp_min(Time::ZERO);
        let clip = Clip::new(
            start,
            DEFAULT_STILL_DURATION,
            ClipSource::Annotation(Box::new(annotation)),
            Time::ZERO,
            None,
        );
        let was_empty = self.timeline_end() == Time::ZERO;
        let id = self.edit("Add annotation", |p| {
            let end = start
                .checked_add(clip.duration)
                .ok_or(EditError::InvalidTime)?;
            let timeline = &mut p.timeline;
            let target = track.unwrap_or_else(|| {
                timeline
                    .tracks
                    .iter()
                    .rposition(|t| !t.is_free(start, end, &[]))
                    .map_or(0, |i| i + 1)
            });
            if target >= timeline.tracks.len() {
                timeline.add_track(timeline.tracks.len());
            }
            let target = target.min(timeline.tracks.len() - 1);
            match timeline.insert_clip(target, clip.clone()) {
                Err(EditError::Overlap | EditError::Locked) => {
                    timeline.add_track(target + 1);
                    timeline.insert_clip(target + 1, clip)
                }
                other => other,
            }
        })?;
        self.set_selection(vec![id]);
        self.settings.show_properties = true;
        if was_empty {
            self.state.timeline.request_fit();
        }
        Some(id)
    }

    /// Imports a finished recording; once probed it is placed at the end of the timeline.
    pub fn import_recording(&mut self, path: PathBuf, cursor: PathBuf) {
        self.import_recording_with_webcam(path, cursor, None);
    }

    /// Imports a finished recording and the webcam file recorded with it; once both are
    /// probed they are placed at the end of the timeline together.
    pub fn import_recording_with_webcam(
        &mut self,
        path: PathBuf,
        cursor: PathBuf,
        webcam: Option<PathBuf>,
    ) {
        let (Ok(path), Ok(cursor), Ok(webcam)) = (
            std::path::absolute(path),
            std::path::absolute(cursor),
            webcam.map(std::path::absolute).transpose(),
        ) else {
            self.notify(ct_i18n::tr("media-failed"), true);
            return;
        };
        if path.is_dir()
            || self
                .pending_recordings
                .iter()
                .any(|recording| recording.path == path)
            || self.recording_is_placed(&path)
        {
            return;
        }
        let (screen, camera, staged) = self.prepare_recording_sources(&path, webcam.as_deref());
        if let Some(id) = screen {
            self.media.use_recording_cursor(id, &cursor);
        } else {
            self.media.import_recording(path.clone(), cursor.clone());
        }
        if let Some(webcam) = &webcam {
            self.media.import([webcam.clone()]);
        }
        self.pending_recordings.push(PendingRecording {
            path,
            cursor,
            webcam,
            screen,
            camera,
            managed: None,
            #[cfg(windows)]
            take: None,
            staged,
        });
        self.state.active_tool = Tool::Media;
        self.settings.show_tools = true;
    }

    /// Places a recording at the end of the timeline in one undo step, every source as a
    /// clip on its own track (see [`crate::recording_placement`]): the screen picture on
    /// the lowest track carrying the recording markers, each recorded sound (microphone,
    /// system audio) on a free track above, and the `webcam` picture as a
    /// picture-in-picture on top. They share the recording's link and sync group, so
    /// speed, freeze and hold commands and clip edits of any part keep them in sync; all
    /// of them are selected. A file whose length could not be read is placed with an assumed
    /// length and a notice. The quick layout is offered afterwards.
    #[cfg(test)]
    fn place_recording(&mut self, media: MediaId, webcam: Option<MediaId>) {
        self.place_recording_items(media, webcam, Vec::new());
    }

    fn place_recording_items(
        &mut self,
        media: MediaId,
        webcam: Option<MediaId>,
        items: Vec<MediaItem>,
    ) -> bool {
        if self.recording_metadata_failed(media) {
            return false;
        }
        if self.project().media(media).is_none() && !items.iter().any(|item| item.id == media) {
            return false;
        }
        let markers = self.recording_markers(media);
        let drawings = self
            .media
            .get(media)
            .map(|entry| entry.recording_drawings.clone())
            .unwrap_or_default();
        let drawing_label = ct_i18n::tr("recording-part-drawings");
        let labels = crate::recording_placement::RecordingLabels::localized();
        let cursor = self
            .media
            .get(media)
            .and_then(|entry| entry.cursor_path())
            .map(std::path::Path::to_owned);
        let was_empty = self.timeline_end() == Time::ZERO;
        let placed = self.edit("Add recording", |p| {
            for item in items {
                if p.media(item.id).is_none() {
                    p.media.push(item);
                }
            }
            if let Some(cursor) = cursor
                && let Some(screen) = p.media.iter_mut().find(|item| item.id == media)
            {
                screen.cursor = Some(cursor);
            }
            let placed = crate::recording_placement::place(p, media, webcam, &markers, &labels)?;
            crate::recording_drawings::attach(p, placed.screen, &drawings, &drawing_label)?;
            Ok(placed)
        });
        if let Some(placed) = placed {
            if !placed.unknown_length.is_empty() {
                let project = self.project();
                let files: Vec<_> = placed
                    .unknown_length
                    .iter()
                    .filter_map(|id| project.media(*id))
                    .map(|item| item.name.clone())
                    .collect();
                // Parts of another file kept their own length: those of the files without
                // one took it, and only they need a shorter end, dragged with the other
                // parts' tracks locked (an end drag of one part trims every part).
                let assumed_all = placed.clips.iter().all(|id| {
                    project
                        .timeline
                        .clip(*id)
                        .and_then(|clip| clip.source.media_id())
                        .is_some_and(|media| placed.unknown_length.contains(&media))
                });
                let message = if assumed_all {
                    "recording-length-unknown"
                } else {
                    "recording-length-unknown-part"
                };
                let text = ct_i18n::tr!(message, files = files.join(", "));
                self.notify(text, true);
            }
            self.set_selection(placed.clips);
            self.state.playhead = placed.start;
            if was_empty {
                self.state.timeline.request_fit();
            }
            if self.state.pending.is_none() {
                ui::quick_layout::open(self, placed.screen, placed.camera);
            }
            return true;
        }
        false
    }

    fn recording_metadata_failed(&mut self, media: MediaId) -> bool {
        let error = self
            .media
            .get(media)
            .and_then(|entry| entry.recording_marker_error.clone());
        if let Some(error) = error {
            // Missing metadata may include masks: never silently place raw footage.
            self.notify(
                ct_i18n::tr!("recorder-metadata-recovery-failed", error = error),
                true,
            );
            true
        } else {
            false
        }
    }

    /// Whether the recorder dialog or the recording bar is showing.
    pub fn is_recorder_open(&self) -> bool {
        #[cfg(windows)]
        {
            self.state.recorder_dialog.is_some()
                || self.recording.is_some()
                || self.state.recorder_region.is_open()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    // ------------------------------------------------------------- documents

    /// Runs `pending` now, or asks about unsaved changes first.
    pub fn request(&mut self, pending: Pending) {
        #[cfg(windows)]
        if self.recording.is_some() {
            return;
        }
        if crate::transcription_review::transcripts::intercept_request(self, &pending) {
            return;
        }
        ui::timeline::commands::close_ducking_editor(self);
        self.state.image_sequence.cancel();
        self.state.project_format.draft = None;
        self.state.track_settings = None;
        self.state.quick_layout = None;
        if self.finish_narration() || self.is_placing_recording() || self.doc.is_dirty() {
            self.state.pending = Some(pending);
        } else {
            self.perform(pending);
        }
    }

    /// Ends a narration before the project is left: it belongs to this project, so it
    /// is placed there and counts as a change to save (the question about unsaved
    /// changes waits until it is placed). Whether a narration is still to be placed; a
    /// take that recorded nothing (or failed) leaves the project as it was.
    fn finish_narration(&mut self) -> bool {
        ui::narration::finish(self);
        ui::narration::in_progress(self)
    }

    /// Whether the question about unsaved changes has to wait: a narration is still
    /// being placed, and saving now would leave it out.
    pub fn is_placing_narration(&self) -> bool {
        ui::narration::in_progress(self)
    }

    /// A completed capture still belongs to this document until adoption finishes.
    pub(crate) fn is_placing_recording(&self) -> bool {
        !self.pending_recordings.is_empty() || self.pending_recovery_import.is_some()
    }

    /// Executes a pending document action (after the prompt, if any).
    pub fn perform(&mut self, pending: Pending) {
        if self.is_placing_recording() {
            self.state.pending = Some(pending);
            return;
        }
        if crate::transcription_review::transcripts::intercept_perform(self, &pending) {
            return;
        }
        match pending {
            Pending::FromTemplate(project) => {
                self.doc.discard_autosave();
                self.load_document(Document::from_template(*project));
            }
            Pending::NewProject => {
                self.doc.discard_autosave();
                self.load_document(Document::new(Project::default(), None));
            }
            Pending::Open(path) => {
                let path = path.or_else(|| {
                    rfd::FileDialog::new()
                        .set_title(Action::OpenProject.label())
                        .add_filter(project_filter_name(), &[ct_brand::PROJECT_EXT])
                        .pick_file()
                });
                if let Some(path) = path {
                    self.open_with_media(path, Vec::new());
                }
            }
            Pending::OpenWithMedia { project, media } => self.open_with_media(project, media),
            Pending::Quit => {
                self.doc.discard_autosave();
                self.allow_close = true;
                self.quit_confirmed_for = (self.doc.instance_id(), self.doc.editor.revision());
            }
        }
    }

    fn open_with_media(&mut self, path: PathBuf, media: Vec<PathBuf>) {
        match Document::open(&path) {
            Ok(doc) => {
                self.doc.discard_autosave();
                self.load_document(doc);
                self.remember_current_project();
                if !media.is_empty() {
                    self.import_files(media);
                }
            }
            Err(err) => self.notify(
                ct_i18n::tr!("error-open-project", error = err.to_string()),
                true,
            ),
        }
    }

    pub(crate) fn load_document(&mut self, doc: Document) {
        self.preview = None;
        self.live_edit = None;
        self.doc = doc;
        self.player.pause();
        self.player
            .reload_sources(Arc::new(self.doc.project().clone()));
        self.player.seek(Time::ZERO);
        self.player_revision = self.doc.editor.revision();
        self.media.reset_for(self.doc.project());
        self.proxies
            .poll(self.doc.instance_id(), &self.media, self.doc.root_project());
        self.player.set_preview_sources(self.proxies.sources());
        self.filmstrips.clear();
        // Cached drawings and cursor logs are keyed by the previous project's ids.
        self.scene_cache = ct_engine::scene_cache::SceneCache::new();
        // Pipelines from a former document must not consume this document's budget.
        if let Some(renderer) = &mut self.canvas_renderer {
            renderer.clear_custom_color_cache();
        }
        // Recordings still being probed belonged to the previous project.
        #[cfg(windows)]
        for pending in &self.pending_recordings {
            if let Some(take) = &pending.take {
                take.finish_import(false);
            }
        }
        self.pending_recordings.clear();
        let (tool, show_tools) = (self.state.active_tool, true);
        let recovery = std::mem::take(&mut self.state.recovery);
        let recovery_offer = self.state.recovery_offer.take();
        self.state = UiState {
            recovery,
            recovery_offer,
            ..UiState::default()
        };
        // Snapping is a setting, not part of the document's view.
        self.state.timeline.snapping = self.settings.snapping;
        self.state.active_tool = tool;
        self.settings.show_tools = show_tools;
        let missing_media = self.project().missing_media().len();
        let missing_cursors = self.project().missing_cursor_files().len();
        let missing_effects = self.project().missing_effect_files().len();
        let mut problems = Vec::new();
        if missing_media > 0 {
            problems.push(ct_i18n::tr!("media-missing", count = missing_media as i64));
        }
        // The screen video has no pointer of its own: without its log it shows none.
        if missing_cursors > 0 {
            problems.push(ct_i18n::tr!(
                "cursor-data-missing",
                count = missing_cursors as i64
            ));
        }
        // Color grades and the watermark are left out without their files.
        if missing_effects > 0 {
            problems.push(ct_i18n::tr!(
                "effect-files-missing",
                count = missing_effects as i64
            ));
        }
        if !problems.is_empty() {
            self.notify(problems.join("\n"), true);
        }
    }

    /// Saves to the current file or asks for one. Returns whether the project was saved.
    pub fn save(&mut self) -> bool {
        match self.doc.path.clone() {
            Some(path) => self.save_to(&path),
            None => self.save_as_dialog(),
        }
    }

    pub fn save_as_dialog(&mut self) -> bool {
        let picked = rfd::FileDialog::new()
            .set_title(Action::SaveProjectAs.label())
            .set_file_name(format!("{}.{}", self.doc.name(), ct_brand::PROJECT_EXT))
            .add_filter(project_filter_name(), &[ct_brand::PROJECT_EXT])
            .save_file();
        match picked {
            Some(mut path) => {
                if path.extension().is_none() {
                    path.set_extension(ct_brand::PROJECT_EXT);
                }
                self.save_to(&path)
            }
            None => false,
        }
    }

    fn remember_current_project(&mut self) {
        if let Some(path) = &self.doc.path {
            self.settings.push_recent(path.clone());
            self.save_settings();
        }
    }

    pub fn save_to(&mut self, path: &std::path::Path) -> bool {
        #[cfg(windows)]
        let internal_take = crate::scene_package::takes::saving_owned_workspace(self, path);
        #[cfg(not(windows))]
        let internal_take = false;
        match self.doc.save_as(path) {
            Ok(()) => {
                // Session workspaces have their own explicit reopening route.
                // Save As to another path retains ordinary recent-project behavior.
                if !internal_take {
                    self.remember_current_project();
                }
                true
            }
            Err(err) => {
                self.notify(
                    ct_i18n::tr!("error-save-project", error = err.to_string()),
                    true,
                );
                false
            }
        }
    }

    pub fn recover(&mut self, path: &std::path::Path) {
        self.recover_offered(path, None);
    }

    pub(crate) fn recover_offered(
        &mut self,
        path: &std::path::Path,
        offered: Option<&same_file::Handle>,
    ) {
        match Document::adopt(path, offered) {
            Ok(doc) => {
                self.load_document(doc);
                self.state.defer_remaining_recovery = !self.state.recovery.is_empty();
            }
            Err(err) => self.notify(
                ct_i18n::tr!("error-open-project", error = err.to_string()),
                true,
            ),
        }
    }

    // ------------------------------------------------------------- settings

    /// Changes the UI language at runtime and persists the choice.
    pub fn set_language(&mut self, ctx: &Context, language: Option<Language>) {
        self.settings.language = language;
        let effective = self.settings.effective_language();
        if effective != self.applied_language {
            ct_i18n::set_language(effective);
            self.fonts.on_language_changed(ctx, effective);
            self.applied_language = effective;
        }
        self.save_settings();
    }

    pub fn set_theme(&mut self, ctx: &Context, theme: ThemeChoice) {
        self.settings.theme = theme;
        crate::theme::apply(ctx, theme);
        self.save_settings();
    }

    // ------------------------------------------------------------- actions

    /// Whether a dialog, a document question, an export or the recorder owns the
    /// window's input: shortcuts and dropped files then do nothing.
    fn modal_owns_input(&self) -> bool {
        self.recording_recovery_open()
            || self.state.palette.is_some()
            || self.state.show_preferences
            || self.state.show_about
            || self.state.update_check.open
            || self.state.pending.is_some()
            || self.can_offer_recovery()
            || self.state.export_dialog.is_some()
            || self.state.export_run.is_some()
            || self.state.project_package.is_busy()
            || self.state.media_replace.is_open()
            || self.state.image_sequence.is_open()
            || self.state.project_theme.open
            || self.state.project_format.is_open()
            || self.state.track_settings.is_some()
            || self.state.timeline.ducking_editor.is_some()
            || self.state.quick_layout.is_some()
            || self.state.batch_export.is_some()
            || self.state.shortcuts.open
            || self.state.goto_time.is_some()
            || self.training_review.is_open()
            || self.is_recorder_open()
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if ui::fullscreen_preview::shortcuts(ctx, self) {
            return;
        }
        if self.modal_owns_input() {
            return;
        }
        // Menus and combo boxes own Escape before canvas editing or selection.
        // Leave the event available for egui to close the active popup.
        if egui::Popup::is_any_open(ctx) && ctx.input(|input| input.key_pressed(egui::Key::Escape))
        {
            return;
        }
        let typing = ctx.text_edit_focused();
        // A drag is one gesture and one undo step. Esc must neither end nor split
        // it: deselecting would finish the live edit while the drag goes on.
        if !typing && self.is_dragging_edit() {
            ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        }
        if !typing
            && self.state.canvas.mode != ui::canvas::CanvasMode::Select
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            ui::canvas::set_mode(self, ui::canvas::CanvasMode::Select);
            return;
        }
        if self.state.markers.open
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.finish_live_edit();
            self.state.markers.open = false;
            self.state.markers.cancel_reveal();
            return;
        }
        if !typing
            && self.state.canvas.cursor_edit.is_some()
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.finish_live_edit();
            self.state.canvas.cursor_edit = None;
            return;
        }
        // Esc below asks whether a freeze region is still edited, and whether the
        // canvas showed it in the frame the user saw.
        ui::picture_region::sync(self);
        let region_shown = self.state.canvas.region_shown;
        let mut triggered = Vec::new();
        ctx.input_mut(|input| {
            // AltGr arrives as Ctrl+Alt and types characters on many layouts
            // (e.g. "@" is AltGr+Q on German keyboards).
            let alt_gr = |event: &egui::Event| {
                matches!(event, egui::Event::Key { modifiers: m, .. }
                    if m.alt && (m.ctrl || m.command))
            };
            if typing && input.events.iter().any(alt_gr) {
                return;
            }
            for (shortcut, action) in self.settings.shortcuts.table() {
                if self.state.canvas.cursor_edit.is_some() && changes_selected_content(action) {
                    continue;
                }
                // Single keys and text-editing chords (Ctrl+A, Ctrl+Z, Ctrl+Delete, …)
                // belong to the focused text field.
                if typing
                    && (!crate::shortcuts::available_while_typing(shortcut)
                        || !works_while_typing(action))
                {
                    continue;
                }
                if input.consume_shortcut(&shortcut) {
                    triggered.push(action);
                }
            }
            if !typing && input.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                triggered.clear();
                // Esc first ends the editing of a freeze region shown on the canvas and
                // keeps its clip selected; the next one deselects. With the region not
                // shown (the playhead away from its clip, a media preview in place of
                // the canvas) the first one deselects.
                if self.state.canvas.region_edit.take().is_none() || !region_shown {
                    self.clear_selection();
                }
            }
        });
        for action in triggered {
            if self.is_enabled(action) {
                self.state.run(action);
            }
        }
    }

    fn process_actions(&mut self, ctx: &Context) {
        let actions = std::mem::take(&mut self.state.queued);
        for action in actions {
            if self.state.fullscreen_preview.owns_frame()
                && !ui::fullscreen_preview::permitted(action)
            {
                continue;
            }
            // An edit requested during a drag (e.g. its shortcut) runs after the drop.
            if waits_for_drag(action) && self.is_dragging_edit() {
                self.state.queued.push(action);
                continue;
            }
            if !self.is_enabled(action) {
                continue;
            }
            self.execute(ctx, action);
            // Commands run after the panels have been drawn. Refresh geometry and
            // accessibility bounds before waiting for the next user input.
            ctx.request_repaint();
        }
    }

    pub(crate) fn execute(&mut self, ctx: &Context, action: Action) {
        #[cfg(windows)]
        if self.recording.is_some() {
            return;
        }
        if self.recording_recovery_open() {
            return;
        }
        if self.state.fullscreen_preview.owns_frame() && !ui::fullscreen_preview::permitted(action)
        {
            return;
        }
        let frame_rate = self.frame_rate();
        let playhead = self.state.playhead;
        let range = self.state.timeline.range;
        let selection = self.state.selection.clone();
        match action {
            Action::FullscreenPreview => ui::fullscreen_preview::toggle(ctx, self),
            Action::NewProject => self.request(Pending::NewProject),
            Action::OpenProject => self.request(Pending::Open(None)),
            Action::RecoverRecordings => self.discover_recordings(ctx),
            Action::SaveProject => {
                self.save();
            }
            Action::SaveProjectAs => {
                self.save_as_dialog();
            }
            Action::ImportMedia => self.import_dialog(),
            Action::ImportImageSequence => crate::image_sequence_import::open(self),
            Action::ImportSvg => crate::svg_artwork::import_dialog(self),
            Action::ImportLottie => crate::lottie_artwork::import_dialog(self),
            Action::CreateScreenshotTutorial => crate::screenshot_tutorial::open(self),
            Action::RemoveUnusedMedia => crate::media_browser::remove_unused(self),
            Action::LinkSelection => ui::clip_links::link(self),
            Action::UnlinkSelection => ui::clip_links::unlink(self),
            Action::ProjectTheme => ui::project_theme::open(self),
            Action::ProjectFormat => crate::project_format::open(self),
            Action::Training => crate::training_review::open(self),
            Action::ExportScenePackage => crate::scene_package::open(self),
            Action::ImportShotlist => crate::scene_package::shotlist::open(self),
            Action::ImportProjectPackage => crate::scene_package::project::open(self),
            Action::GuidedTakes => crate::scene_package::takes::open(self),
            Action::TrackSettings => ui::track_settings::open(self, self.state.focused_track),
            Action::PackProject => ui::project_package::pack_dialog(ctx, self),
            Action::UnpackProject => ui::project_package::unpack_dialog(ctx, self),
            Action::BatchExport => ui::batch_export::open(self),
            // An open live edit is committed first: undo then reverts exactly that
            // edit, and redo is not discarded later by the gesture's own undo step.
            Action::Undo => {
                self.finish_live_edit();
                let step = self.doc.editor.undo_id();
                if self.doc.editor.undo() {
                    ui::speed::range_after_history(self, step, false);
                }
                self.after_history_change();
            }
            Action::Redo => {
                self.finish_live_edit();
                let step = self.doc.editor.redo_id();
                if self.doc.editor.redo() {
                    ui::speed::range_after_history(self, step, true);
                }
                self.after_history_change();
            }
            Action::Copy => self.copy(),
            Action::Cut => {
                let content = self.edit("Cut", |p| {
                    let mut content = match range {
                        Some((start, end)) => p.timeline.cut_range(start, end)?,
                        None => {
                            let content = p.timeline.copy_clips(&selection);
                            p.timeline.delete_clips(&selection)?;
                            content
                        }
                    };
                    content.retain_media(p)?;
                    Ok(content)
                });
                if let Some(content) = content {
                    self.state.timeline.range = None;
                    self.remember_clipboard(content);
                    self.prune_selection();
                }
            }
            Action::Paste => {
                if let Some(mut content) = self.state.clipboard.clone() {
                    content.preserve_external_matte_sources = self
                        .state
                        .clipboard_scope
                        .as_ref()
                        .is_some_and(|(path, epoch)| {
                            path == self.doc.editor.path()
                                && *epoch == self.doc.editor.identity_epoch()
                        });
                    let track = self.state.focused_track;
                    let reserved = self.media.reservations_for(self.doc.root_project());
                    if let Some(ids) = self.edit("Paste", |p| {
                        p.reserve_media_ids(&reserved);
                        content.paste_into(p, playhead, track)
                    }) {
                        self.media.observe_project(self.doc.root_project());
                        self.set_selection(ids);
                    }
                }
            }
            Action::Duplicate => {
                if let Some(ids) = self.edit(&Action::Duplicate.label(), |p| {
                    crate::duplication::duplicate(p, &selection)
                }) {
                    self.set_selection(ids);
                }
            }
            // A selected audio point is removed instead of its clip.
            Action::Delete if ui::timeline::audio::remove_selected_point(self) => {}
            Action::Delete => {
                match range {
                    Some((start, end)) => {
                        if self
                            .edit("Delete range", |p| {
                                p.timeline.delete_range(start, end, None, false)
                            })
                            .is_some()
                        {
                            self.state.timeline.range = None;
                        }
                    }
                    None => {
                        self.edit("Delete", |p| p.timeline.delete_clips(&selection));
                    }
                }
                self.prune_selection();
            }
            Action::RippleDelete => {
                match range {
                    Some((start, end)) => {
                        if self
                            .edit("Ripple delete range", |p| {
                                p.timeline.delete_range(start, end, None, true)
                            })
                            .is_some()
                        {
                            self.state.timeline.range = None;
                            self.seek_timeline(start);
                        }
                    }
                    None => {
                        self.edit("Ripple delete", |p| {
                            p.timeline.ripple_delete_clips(&selection)
                        });
                    }
                }
                self.prune_selection();
            }
            Action::Split => {
                let ids = if selection.is_empty() {
                    self.project().timeline.clips_at(playhead)
                } else {
                    selection
                };
                self.edit("Split", |p| p.timeline.split(&ids, playhead));
            }
            Action::SelectAll => {
                self.set_selection(self.project().timeline.all_clip_ids());
            }
            Action::AddMarker => {
                self.edit("Add marker", |p| Ok(p.timeline.add_marker(playhead, "")));
            }
            Action::AddClipMarker => ui::markers::add_clip(self),
            Action::ManageMarkers => ui::markers::open(self),
            Action::AddTrack => {
                self.edit("Add track", |p| {
                    Ok(p.timeline.add_track(p.timeline.tracks.len()))
                });
            }
            Action::CommandPalette => {
                self.state.palette = Some(Default::default());
            }
            Action::Preferences => {
                self.fonts.ensure_cjk(ctx, self.applied_language);
                self.state.show_preferences = true;
            }
            Action::CheckForUpdates => self.state.update_check.check_manually(ctx),
            Action::BackgroundRemovalModel => crate::background_model::open(self, ctx),
            Action::About => self.state.show_about = true,
            Action::ToggleTools => {
                self.settings.show_tools = !self.settings.show_tools;
                self.save_settings();
            }
            Action::ToggleProperties => {
                self.settings.show_properties = !self.settings.show_properties;
                self.save_settings();
            }
            Action::ToggleTheme => {
                let next = if ctx.global_style().visuals.dark_mode {
                    ThemeChoice::Light
                } else {
                    ThemeChoice::Dark
                };
                self.set_theme(ctx, next);
            }
            Action::TimelineZoomIn => self.state.timeline.zoom_by(1.5),
            Action::TimelineZoomOut => self.state.timeline.zoom_by(1.0 / 1.5),
            Action::TimelineZoomFit => self.state.timeline.request_fit(),
            Action::PlayPause => match &mut self.preview {
                Some(preview) => preview.player_mut().toggle(),
                None => {
                    // Playback starts at the playhead, not at the frame shown for a
                    // dragged edge.
                    if !self.player.is_playing() {
                        self.state.preview_time = None;
                    }
                    self.enter_loop_before_play();
                    self.sync_player();
                    self.player.toggle();
                }
            },
            Action::GotoStart => match &mut self.preview {
                Some(preview) => preview.player_mut().seek(Time::ZERO),
                None => self.seek_timeline(Time::ZERO),
            },
            Action::GotoEnd => match &mut self.preview {
                Some(preview) => {
                    let end = preview.player().duration();
                    preview.player_mut().seek(end);
                }
                None => self.seek_timeline(self.timeline_end()),
            },
            Action::PrevFrame => match &mut self.preview {
                Some(preview) => preview.step(-1),
                None => {
                    self.seek_timeline(frame_rate.offset_frames(playhead, -1).clamp_min(Time::ZERO))
                }
            },
            Action::NextFrame => match &mut self.preview {
                Some(preview) => preview.step(1),
                None => {
                    // Transport may pass the content end, but not Time's domain.
                    self.seek_timeline(frame_rate.offset_frames(playhead, 1));
                }
            },
            Action::PrevEditPoint => self.jump(false, false),
            Action::NextEditPoint => self.jump(false, true),
            Action::PrevMarker => self.jump(true, false),
            Action::NextMarker => self.jump(true, true),
            Action::GoToTime => ui::goto_time::open(self),
            Action::MarkIn => self.mark_range(self.range_after_mark_in()),
            Action::MarkOut => self.mark_range(self.range_after_mark_out()),
            Action::LoopPlayback => self.toggle_loop(),
            Action::ToggleSnapping => self.set_snapping(!self.state.timeline.snapping),
            Action::NudgeLeft => self.nudge(-1),
            Action::NudgeRight => self.nudge(1),
            Action::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Action::Export => {
                self.player.pause();
                self.state.export_dialog = Some(ui::export_dialog::ExportDialog::new(self));
            }
            Action::ExportFrame => self.export_frame(ctx),
            Action::Record | Action::SelectRecordingRegion => {
                self.player.pause();
                #[cfg(windows)]
                {
                    let defaults = match crate::scene_package::takes::recording_defaults(self) {
                        Ok(Some(defaults)) => defaults,
                        Ok(None) => self.settings.recording.clone(),
                        Err(error) => {
                            self.notify(error.to_string(), true);
                            return;
                        }
                    };
                    self.state.recorder_dialog =
                        Some(crate::scene_package::takes::setup_dialog(self, &defaults));
                    if action == Action::SelectRecordingRegion
                        && let Some(dialog) = &mut self.state.recorder_dialog
                    {
                        dialog.use_region_source();
                    }
                }
            }
            Action::FreezeFrame => ui::speed::freeze_frame(self),
            Action::HoldFirstFrame => ui::speed::hold_frame(self, ct_model::Edge::Start),
            Action::HoldLastFrame => ui::speed::hold_frame(self, ct_model::Edge::End),
            Action::SpeedUp => ui::speed::step_speed(self, true),
            Action::SlowDown => ui::speed::step_speed(self, false),
            Action::NormalSpeed => ui::speed::set_speed(self, ct_model::Speed::NORMAL),
            Action::GroupSelection => ui::groups::group_selection(self),
            Action::OpenGroup => {
                if let Some(id) = ui::groups::selected(self) {
                    ui::groups::open(self, id);
                }
            }
            Action::Ungroup => ui::groups::ungroup_selection(self),
        }
    }

    /// Saves the composition at the playhead as a PNG at canvas size.
    fn export_frame(&mut self, ctx: &Context) {
        if self.state.export_run.is_some() {
            return;
        }
        let time = ui::groups::root_time(self, self.state.playhead);
        let name = format!("{} {}.png", self.doc.name(), time.clock().replace(':', "-"));
        // A PNG cannot carry the marking of synthetic media. A single picture has
        // no export window to say so in: it is said in the title of the dialog
        // that asks where to save it, and as a notice with the export.
        let unmarked = crate::export_marking::of_picture(self.root_project(), time)
            .map(|reasons| ct_i18n::tr!("export-frame-unmarked", reasons = reasons));
        let title = match &unmarked {
            Some(warning) => format!("{} — {warning}", Action::ExportFrame.label()),
            None => Action::ExportFrame.label(),
        };
        if let Some(warning) = unmarked {
            self.notify(warning, true);
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title(title)
            .set_file_name(name)
            .add_filter("PNG", &["png"])
            .save_file()
        else {
            return;
        };
        ui::export_dialog::start_frame(ctx, self, path);
    }

    fn copy(&mut self) {
        let timeline = &self.project().timeline;
        let mut content = match self.state.timeline.range {
            Some((start, end)) => timeline.copy_range(start, end),
            None => timeline.copy_clips(&self.state.selection),
        };
        match content.retain_media(self.project()) {
            Ok(()) => self.remember_clipboard(content),
            Err(error) => self.notify_edit_error(&error),
        }
    }

    fn remember_clipboard(&mut self, content: ClipboardContent) {
        if !content.clips.is_empty() || !content.captions.is_empty() {
            self.state.clipboard_scope = Some((
                self.doc.editor.path().to_owned(),
                self.doc.editor.identity_epoch(),
            ));
            self.media.observe_project(self.doc.root_project());
            self.state.clipboard = Some(content);
        }
    }

    fn after_history_change(&mut self) {
        ui::groups::sync(self);
        ui::clip_links::sync_selection(self);
        self.prune_selection();
        self.media.sync(self.doc.root_project());
    }

    pub fn sync_composition_levels(&mut self) {
        let scope = crate::composition_levels::Scope {
            document: self.doc.instance_id(),
            epoch: self.doc.editor.identity_epoch(),
            path: self.doc.editor.path().to_vec(),
        };
        self.composition_levels
            .sync(self.doc.project(), scope, self.doc.editor.revision());
    }

    pub fn audio_level_status(
        &mut self,
        ctx: &Context,
        at: Time,
    ) -> crate::composition_levels::Status {
        // Properties may have changed audio after this pass's initial player sync.
        self.sync_composition_levels();
        self.composition_levels
            .status_at(ctx, at, self.player.is_playing())
    }

    pub fn refresh_audio_levels(&mut self) {
        self.sync_composition_levels();
        self.composition_levels.refresh();
    }

    pub fn retry_audio_levels(&mut self) {
        self.sync_composition_levels();
        self.composition_levels.retry();
    }

    fn seek_timeline(&mut self, time: Time) {
        self.state.preview_time = None;
        self.state.playhead = time;
        self.player.seek(time);
    }

    /// Keeps the timeline player in step with the project and the playhead.
    fn sync_player(&mut self) {
        self.sync_composition_levels();
        let revision = self.doc.editor.revision();
        if revision != self.player_revision {
            if self.preview.as_ref().is_some_and(|preview| {
                self.doc
                    .root_project()
                    .media(preview.media)
                    .is_none_or(|item| !preview.matches(item))
            }) {
                self.preview = None;
            }
            // A root media replacement retains IDs, so cached thumbnails and
            // waveforms need the same revision-driven refresh as the decoders.
            self.media.sync(self.doc.root_project());
            self.player
                .set_project(Arc::new(self.doc.project().clone()));
            self.player_revision = revision;
        }
        let shown = self.shown_time();
        if !self.player.is_playing() && shown != self.player.position() {
            self.player.seek(shown);
        }
    }

    fn sync_window_title(&mut self, ctx: &Context) {
        let dirty = if self.doc.is_dirty() { " •" } else { "" };
        let title = format!("{}{dirty} – {}", self.doc.name(), ct_brand::APP_NAME);
        if title != self.window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    /// Whether the user confirmed quitting for the document as it is now. An edit
    /// or another document while closing waits for background work withdraws the
    /// confirmation, so the unsaved-changes question comes again.
    fn quit_confirmed(&mut self) -> bool {
        if self.allow_close
            && self.quit_confirmed_for != (self.doc.instance_id(), self.doc.editor.revision())
        {
            self.allow_close = false;
        }
        self.allow_close
    }

    fn handle_close_request(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.quit_confirmed()
                && crate::transcription_review::transcripts::intercept_close(self)
            {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                return;
            }
            if let Some(recovery) = &mut self.recording_recovery {
                recovery.cancel();
            }
            if self.state.preferences.is_busy() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                return;
            }
            self.state.preferences.cancel();
            self.state.show_preferences = false;
            ui::fullscreen_preview::exit(ctx, self);
            self.state.image_sequence.cancel();
            self.state.project_format.draft = None;
            self.state.track_settings = None;
            ui::timeline::commands::close_ducking_editor(self);
            if !self.allow_close {
                self.state.quick_layout = None;
                if self.finish_narration() || self.is_placing_recording() || self.doc.is_dirty() {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    self.state.pending = Some(Pending::Quit);
                    return;
                }
            }
            // Quitting is decided. The process exit would cut off workers that own
            // files on disk (export staging, speech-model copies) and leave those
            // behind, so they are cancelled and the window closes once they ended.
            // Work that ignores its cancellation must not keep the app open: a
            // second close request while waiting closes at once.
            if self.stop_background_work() {
                if self.close_when_idle {
                    log::warn!("closing before the cancelled background work ended");
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    self.notify(ct_i18n::tr("close-stopping-work"), false);
                    self.close_when_idle = true;
                    return;
                }
            }
            // Also a checkpoint written while closing waited is no work to recover.
            self.doc.discard_autosave();
        }
    }

    /// Cancels the background work that owns files on disk (a single or batch
    /// export, speech recognition) and reports whether some of it still runs.
    fn stop_background_work(&mut self) -> bool {
        let export = self.state.export_run.as_mut().is_some_and(|run| {
            run.poll();
            if !run.is_finished() {
                run.cancel();
            }
            !run.is_finished()
        });
        let batch = self
            .state
            .batch_export
            .as_mut()
            .is_some_and(|batch| batch.stop());
        if self.transcription_review.is_busy() {
            crate::transcription_review::cancel(self);
        }
        export || batch || self.transcription_review.is_busy()
    }

    /// eframe shows no frame for a minimized window but still runs `logic`, and a
    /// close request (from the taskbar) then closes the window unless `logic`
    /// cancels it. A close that has to ask about unsaved work or wait for background
    /// work that owns files on disk needs the window: it comes back, and its next
    /// shown frame closes again through [`Self::handle_close_request`].
    fn close_hidden(&mut self, ctx: &Context) {
        let hidden_close =
            ctx.input(|i| i.viewport().close_requested() && i.viewport().visible() == Some(false));
        if !hidden_close || !self.close_needs_window() {
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        self.close_after_restore = true;
        ctx.request_repaint();
    }

    /// Whether closing would ask a question or wait for background work, which the
    /// user has to see. Mirrors what [`Self::handle_close_request`] stops for.
    fn close_needs_window(&mut self) -> bool {
        let unsaved = !self.quit_confirmed()
            && (self.doc.is_dirty()
                || self.is_placing_narration()
                || self.is_placing_recording()
                || crate::transcription_review::transcripts::close_would_ask(self));
        let export = self.state.export_run.as_mut().is_some_and(|run| {
            run.poll();
            !run.is_finished()
        });
        unsaved
            || export
            || self
                .state
                .batch_export
                .as_ref()
                .is_some_and(|batch| batch.is_running())
            || self.transcription_review.is_busy()
            || self.state.preferences.is_busy()
            || self.state.pending.is_some()
            || self.close_when_idle
    }

    /// Closes the window once the work cancelled for closing has ended.
    fn close_when_work_ended(&mut self, ctx: &Context) {
        if self.close_when_idle {
            if self.stop_background_work() {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            } else {
                // The close request runs through the ordinary checks again.
                self.close_when_idle = false;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        } else if self.allow_close {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    /// Draws one frame. Also used by UI tests.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        crate::automation::tick(self, ui.ctx());
        ui::audio_stream::begin_frame(self, ui.ctx());
        crate::embedded_artwork::begin_frame(self, ui.ctx());
        crate::transcription_review::update(self, ui.ctx());
        crate::background_model::update(self, ui.ctx());
        crate::mask_analysis::update(self, ui.ctx());
        crate::alignment_review::update(self, ui.ctx());
        crate::timed_layout_review::update(self);
        crate::training_review::update(self);
        crate::scene_package::update(self, ui.ctx());
        crate::scene_package::shotlist::update(self, ui.ctx());
        crate::scene_package::project::update(self, ui.ctx());
        crate::scene_package::takes::update(self, ui.ctx());
        ui::proxy_batch::sync(self);
        ui::properties::snapshot::retire(self);
        ui::captions::fade_durations::sync(self);
        self.show_frame(ui);
        crate::transcription_review::show_window(self, ui.ctx());
        crate::background_model::show_window(self, ui.ctx());
        crate::alignment_review::show_window(self, ui.ctx());
        crate::timed_layout_review::show_window(self, ui.ctx());
        crate::training_review::show_window(self, ui.ctx());
        crate::scene_package::show_window(self, ui.ctx());
        crate::scene_package::shotlist::show_window(self, ui.ctx());
        crate::scene_package::project::show_window(self, ui.ctx());
        crate::scene_package::takes::show_window(self, ui.ctx());
        crate::screenshot_tutorial::show_window(self, ui.ctx());
        crate::custom_color::show_window(self, ui.ctx());
        crate::automation::panel::show_window(self, ui.ctx());
        crate::automation::tick(self, ui.ctx());
        crate::transcription_review::update(self, ui.ctx());
        crate::background_model::update(self, ui.ctx());
        crate::mask_analysis::update(self, ui.ctx());
        crate::alignment_review::update(self, ui.ctx());
        crate::timed_layout_review::update(self);
        crate::training_review::update(self);
        crate::scene_package::update(self, ui.ctx());
        crate::scene_package::shotlist::update(self, ui.ctx());
        crate::scene_package::project::update(self, ui.ctx());
        crate::scene_package::takes::update(self, ui.ctx());
        ui::proxy_batch::sync(self);
        ui::properties::snapshot::retire(self);
        ui::captions::fade_durations::sync(self);
        // A command after painting can replace the document or focused owner.
        // Submit only the accepted generation's complete demand, including an
        // empty frame on recorder/region early returns or media-only previews.
        self.sync_composition_levels();
        self.composition_levels.end_frame();
        ui::audio_stream::end_frame(self, ui.ctx());
        crate::embedded_artwork::end_frame(self, ui.ctx());
    }

    fn show_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.poll_preferences(&ctx);
        // Before the recording bar or region picker returns early: capture
        // preempts automatic proxy work (no proxy polling happens until then).
        self.hold_automatic_proxies();
        self.state.recorder_region.begin_frame();
        self.state.fullscreen_preview.begin_frame();
        self.filmstrips.begin_frame();
        self.composition_levels.begin_frame();
        crate::silence_review::update(self, &ctx);
        if self.state.recorder_region.owns_frame() {
            if let Some(result) = ui::recorder_region::show(ui, &mut self.state.recorder_region) {
                match result {
                    Ok(ui::recorder_region::Pick::Region(selection)) => {
                        #[cfg(windows)]
                        if let Some(dialog) = &mut self.state.recorder_dialog {
                            dialog.apply_selection(selection);
                        } else {
                            crate::automation::finish_recording_region(self, Some(selection));
                        }
                        #[cfg(not(windows))]
                        let _ = selection;
                    }
                    #[cfg(windows)]
                    Ok(ui::recorder_region::Pick::Window(window)) => {
                        if let Some(dialog) = &mut self.state.recorder_dialog {
                            dialog.apply_window_selection(window);
                        }
                    }
                    Err(error) => self.notify(error, true),
                }
            }
            self.state.queued.clear();
            if !self.state.recorder_region.is_open() {
                #[cfg(windows)]
                crate::automation::finish_recording_region(self, None);
                ctx.request_repaint();
            }
            self.filmstrips.end_frame();
            return;
        }
        #[cfg(windows)]
        if self.recording.is_some() {
            self.state.queued.clear();
            ui::recorder::show_bar(ui, self);
            self.filmstrips.end_frame();
            return;
        }
        // A close request while minimized brought the window back (`close_hidden`).
        // Now that it is shown, the close runs through the ordinary checks.
        if std::mem::take(&mut self.close_after_restore) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.handle_close_request(&ctx);
        self.pointer_down = ctx.input(|i| i.pointer.any_down());
        // Typing keeps a live edit open across clicks. A click ends it, so whatever
        // the click starts (a canvas drag, another value) is an undo step of its own.
        if ctx.text_edit_focused() && ctx.input(|i| i.pointer.any_pressed()) {
            self.finish_live_edit();
        }
        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);
        if let Some(version) = self.state.update_check.poll()
            && self.settings.auto_check_updates
        {
            let message = ct_i18n::tr!("updates-available-notice", version = version);
            self.notify(message, false);
        }
        if self.settings.auto_check_updates
            && !self.modal_owns_input()
            && !self.state.fullscreen_preview.is_open()
        {
            self.state.update_check.check_automatically(&ctx);
        }
        self.media.poll(&ctx);
        self.poll_recording_recovery();
        ui::library::update(self);
        crate::media_replace::update(self);
        crate::image_sequence_import::update(self);
        ui::project_package::update(self);
        self.adopt_imported_media();
        ui::groups::sync(self);
        ui::clip_links::sync_selection(self);
        self.sync_player();
        self.sync_preview_proxies(&ctx);
        if let Some(preview) = &mut self.preview {
            preview.update(&ctx);
        }
        let (was_playing, before) = (self.player.is_playing(), self.player.position());
        self.player.update();
        self.wrap_loop(was_playing, before);
        self.poll_preview_proxy_events();
        ui::narration::update(self, &ctx);
        if self.player.is_playing() {
            self.state.playhead = self.player.position();
            ctx.request_repaint();
        } else if self.player.position() != self.shown_time() {
            // Playback reached the end.
            self.state.playhead = self.player.position();
        }

        // Right-to-left languages mirror the shell from this pass on.
        ui::direction::set_rtl(&ctx, self.applied_language.is_rtl());
        if self.state.fullscreen_preview.is_open() {
            ui::fullscreen_preview::show(ui, self);
        } else {
            ui::menu_bar::show(ui, self);
            ui::toolbar::show(ui, self);
            ui::timeline::show(ui, self);
            ui::tools::show(ui, self);
            if self.settings.show_properties {
                ui::properties::show(ui, self);
            }
            ui::canvas::show(ui, self);

            ui::palette::show(&ctx, self);
            ui::proxy_batch::show(&ctx, self);
            ui::preferences::show(&ctx, self);
            ui::about::show(&ctx, self);
            self.state.update_check.show(&ctx);
            ui::goto_time::show(&ctx, self);
            ui::project_theme::show(ui, self);
            ui::project_format::show(ui, self);
            ui::markers::editor::show(ui, self);
            ui::track_settings::show(&ctx, self);
            crate::media_replace::show(&ctx, self);
            ui::image_sequence::show(&ctx, self);
            ui::project_package::show(&ctx, self);
            ui::quick_layout::show(&ctx, self);
            ui::batch_export::show(&ctx, self);
            ui::export_dialog::show(&ctx, self);
            #[cfg(windows)]
            ui::recorder::show_dialog(&ctx, self);
        }
        // Document/recovery questions must remain above any open tool or worker.
        self.show_recording_recovery(&ctx);
        ui::dialogs::show(&ctx, self);
        if !self.state.fullscreen_preview.owns_frame() {
            ui::canvas::drop_overlay(&ctx);
        }

        self.process_actions(&ctx);
        // A live edit ends when the pointer is released and no value is being typed.
        if self.live_edit.is_some()
            && !ctx.input(|i| i.pointer.any_down())
            && !ctx.text_edit_focused()
        {
            self.finish_live_edit();
        }
        self.close_when_work_ended(&ctx);
        // Once the user saved or discarded the work to quit, closing may still wait
        // for background work: a checkpoint then would offer discarded work again.
        // Crash protection that stopped working must not go unnoticed.
        if !self.quit_confirmed()
            && let Some(error) = self.doc.autosave_if_due()
        {
            self.notify(
                ct_i18n::tr!("error-autosave", error = error.to_string()),
                true,
            );
        }
        self.filmstrips.end_frame();
        self.sync_window_title(&ctx);
        if let Some(text) = self.state.clipboard_text.take() {
            ctx.copy_text(text);
        }
    }
}

/// Cursor editing owns its selected point; clip commands remain unavailable until
/// the mode is left, consistently across shortcuts, menus and the palette.
fn changes_selected_content(action: Action) -> bool {
    matches!(
        action,
        Action::ImportSvg
            | Action::ImportLottie
            | Action::CreateScreenshotTutorial
            | Action::Cut
            | Action::AddClipMarker
            | Action::RemoveUnusedMedia
            | Action::LinkSelection
            | Action::UnlinkSelection
            | Action::Paste
            | Action::Duplicate
            | Action::Delete
            | Action::RippleDelete
            | Action::Split
            | Action::GroupSelection
            | Action::OpenGroup
            | Action::Ungroup
            | Action::SelectAll
            | Action::FreezeFrame
            | Action::HoldFirstFrame
            | Action::HoldLastFrame
            | Action::SpeedUp
            | Action::SlowDown
            | Action::NormalSpeed
            | Action::NudgeLeft
            | Action::NudgeRight
    )
}

/// Navigation, copying and whole-project commands remain available while an
/// enclosing group is locked. Child track metadata is part of that local scope.
fn changes_focused_scope(action: Action) -> bool {
    matches!(
        action,
        Action::ImportSvg
            | Action::ImportLottie
            | Action::CreateScreenshotTutorial
            | Action::Cut
            | Action::Paste
            | Action::Duplicate
            | Action::Delete
            | Action::RippleDelete
            | Action::Split
            | Action::GroupSelection
            | Action::Ungroup
            | Action::LinkSelection
            | Action::UnlinkSelection
            | Action::AddMarker
            | Action::AddClipMarker
            | Action::AddTrack
            | Action::TrackSettings
            | Action::FreezeFrame
            | Action::HoldFirstFrame
            | Action::HoldLastFrame
            | Action::SpeedUp
            | Action::SlowDown
            | Action::NormalSpeed
            | Action::NudgeLeft
            | Action::NudgeRight
    )
}

impl eframe::App for EditorApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        crate::scene_package::update(self, ctx);
        crate::scene_package::shotlist::update(self, ctx);
        crate::scene_package::project::update(self, ctx);
        crate::scene_package::takes::update(self, ctx);
        // A recording answers a close request itself (recorder::tick_hidden).
        #[cfg(windows)]
        let recording = self.recording.is_some();
        #[cfg(not(windows))]
        let recording = false;
        #[cfg(windows)]
        if !ui::recorder::hidden_approved_close(ctx, self) {
            ui::recorder::tick_hidden(ctx, self);
        }
        #[cfg(windows)]
        crate::automation::tick_hidden(self, ctx);
        if !recording {
            self.close_hidden(ctx);
        }
    }

    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        self.window_observation.observe(ctx, raw);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.state.recorder_region.owns_frame() {
            [0.0; 4]
        } else {
            [12.0 / 255.0, 12.0 / 255.0, 12.0 / 255.0, 1.0]
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.window_handle.is_none() {
            self.window_handle = native_handle(frame);
        }
        self.show(ui);
    }
}

/// The HWND of the main window (used to hide it from screen capture).
fn native_handle(frame: &eframe::Frame) -> Option<usize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match frame.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as usize),
        _ => None,
    }
}

/// Whether the shortcut of `action` may fire while a text field has focus: document
/// and window commands do, editing commands would take the field's own chords
/// (select all, undo, delete word, clipboard) and act on the timeline instead.
fn works_while_typing(action: Action) -> bool {
    match action {
        Action::RecoverRecordings
        | Action::NewProject
        | Action::OpenProject
        | Action::SaveProject
        | Action::SaveProjectAs
        | Action::ProjectTheme
        | Action::ProjectFormat
        | Action::Training
        | Action::ExportScenePackage
        | Action::ImportShotlist
        | Action::ImportProjectPackage
        | Action::GuidedTakes
        | Action::PackProject
        | Action::UnpackProject
        | Action::ImportMedia
        | Action::ImportImageSequence
        | Action::ImportSvg
        | Action::ImportLottie
        | Action::CreateScreenshotTutorial
        | Action::Export
        | Action::BatchExport
        | Action::ExportFrame
        | Action::Record
        | Action::SelectRecordingRegion
        | Action::CommandPalette
        | Action::Preferences
        | Action::ToggleTools
        | Action::ToggleProperties
        | Action::ToggleTheme
        | Action::FullscreenPreview
        | Action::TimelineZoomIn
        | Action::TimelineZoomOut
        | Action::TimelineZoomFit
        | Action::CheckForUpdates
        | Action::BackgroundRemovalModel
        | Action::About
        | Action::Quit => true,
        Action::Undo
        | Action::RemoveUnusedMedia
        | Action::LinkSelection
        | Action::UnlinkSelection
        | Action::Redo
        | Action::Cut
        | Action::Copy
        | Action::Paste
        | Action::Duplicate
        | Action::Delete
        | Action::RippleDelete
        | Action::Split
        | Action::GroupSelection
        | Action::OpenGroup
        | Action::Ungroup
        | Action::SelectAll
        | Action::PlayPause
        | Action::GotoStart
        | Action::GotoEnd
        | Action::PrevFrame
        | Action::NextFrame
        | Action::AddMarker
        | Action::AddClipMarker
        | Action::ManageMarkers
        | Action::AddTrack
        | Action::TrackSettings
        | Action::FreezeFrame
        | Action::HoldFirstFrame
        | Action::HoldLastFrame
        | Action::SpeedUp
        | Action::SlowDown
        | Action::NormalSpeed
        | Action::PrevEditPoint
        | Action::NextEditPoint
        | Action::PrevMarker
        | Action::NextMarker
        | Action::GoToTime
        | Action::MarkIn
        | Action::MarkOut
        | Action::LoopPlayback
        | Action::ToggleSnapping
        | Action::NudgeLeft
        | Action::NudgeRight => false,
    }
}

/// Whether `action` waits for the end of a drag that changes the project. Undo and
/// redo are unavailable during a drag instead: run after it, they would revert the
/// drag rather than the step they were meant for.
fn waits_for_drag(action: Action) -> bool {
    match action {
        Action::ImportSvg
        | Action::ImportLottie
        | Action::CreateScreenshotTutorial
        | Action::Cut
        | Action::RemoveUnusedMedia
        | Action::LinkSelection
        | Action::UnlinkSelection
        | Action::Paste
        | Action::Duplicate
        | Action::Delete
        | Action::RippleDelete
        | Action::Split
        | Action::GroupSelection
        | Action::OpenGroup
        | Action::Ungroup
        | Action::AddMarker
        | Action::AddClipMarker
        | Action::ManageMarkers
        | Action::AddTrack
        | Action::TrackSettings
        | Action::FreezeFrame
        | Action::HoldFirstFrame
        | Action::HoldLastFrame
        | Action::SpeedUp
        | Action::SlowDown
        | Action::NormalSpeed
        | Action::GoToTime
        | Action::MarkIn
        | Action::MarkOut
        | Action::NudgeLeft
        | Action::NudgeRight => true,
        Action::RecoverRecordings
        | Action::NewProject
        | Action::OpenProject
        | Action::SaveProject
        | Action::SaveProjectAs
        | Action::ProjectTheme
        | Action::ProjectFormat
        | Action::Training
        | Action::ExportScenePackage
        | Action::ImportShotlist
        | Action::ImportProjectPackage
        | Action::GuidedTakes
        | Action::PackProject
        | Action::UnpackProject
        | Action::ImportMedia
        | Action::ImportImageSequence
        | Action::Export
        | Action::BatchExport
        | Action::ExportFrame
        | Action::Record
        | Action::SelectRecordingRegion
        | Action::Undo
        | Action::Redo
        | Action::Copy
        | Action::SelectAll
        | Action::CommandPalette
        | Action::Preferences
        | Action::ToggleTools
        | Action::ToggleProperties
        | Action::ToggleTheme
        | Action::FullscreenPreview
        | Action::TimelineZoomIn
        | Action::TimelineZoomOut
        | Action::TimelineZoomFit
        | Action::PlayPause
        | Action::GotoStart
        | Action::GotoEnd
        | Action::PrevFrame
        | Action::NextFrame
        | Action::PrevEditPoint
        | Action::NextEditPoint
        | Action::PrevMarker
        | Action::NextMarker
        | Action::LoopPlayback
        | Action::ToggleSnapping
        | Action::CheckForUpdates
        | Action::BackgroundRemovalModel
        | Action::About
        | Action::Quit => false,
    }
}

fn project_filter_name() -> String {
    ct_i18n::tr!("dialog-filter-project", app = ct_brand::APP_NAME)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ui::annotations::{Category, presets};
    use ct_model::media::stream_title;
    use ct_model::{AudioStreamInfo, MediaInfo, VideoStreamInfo};
    use egui::{Key, Modifiers, Pos2};
    use egui_kittest::Harness;

    pub(crate) type TestHarness = Harness<'static, Option<EditorApp>>;

    pub(crate) fn secs(s: f64) -> Time {
        Time::from_seconds(s)
    }

    /// Unit-test apps share an English global translator, regardless of the OS locale.
    pub(crate) fn settings() -> Settings {
        Settings {
            language: Some(Language::English),
            ..Settings::default()
        }
    }

    /// The editor in English without a GPU, one frame shown (the UI tests of other
    /// modules use it too).
    pub(crate) fn harness() -> TestHarness {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .with_pixels_per_point(1.0)
            .build_ui_state(
                |ui, app: &mut Option<EditorApp>| {
                    app.get_or_insert_with(|| EditorApp::new(ui.ctx(), settings(), None, None))
                        .show(ui);
                },
                None,
            );
        h.step();
        h
    }

    pub(crate) fn app(h: &mut TestHarness) -> &mut EditorApp {
        h.state_mut()
            .as_mut()
            .expect("app is created on the first frame")
    }

    /// A shape from 0 to 5 s on the lowest track, selected, with the playhead on it.
    fn shape_on_timeline(h: &mut TestHarness) -> ClipId {
        let a = app(h);
        let shape = presets(Category::Shapes)[0].clone();
        let id = a.add_annotation(shape, Some(0), Time::ZERO).unwrap();
        a.state.timeline.snapping = false;
        a.state.playhead = secs(2.5);
        for _ in 0..3 {
            h.step();
        }
        id
    }

    /// Moves the pointer from `from` to `to` over a few frames.
    fn move_pointer(h: &mut TestHarness, from: Pos2, to: Pos2) {
        for i in 1..=4 {
            h.hover_at(from + (to - from) * (i as f32 / 4.0));
            h.step();
        }
    }

    /// Presses the button at `from` and drags to `to`; the button stays held.
    fn press_and_drag(h: &mut TestHarness, from: Pos2, to: Pos2) {
        h.hover_at(from);
        h.step();
        h.drag_at(from);
        h.step();
        move_pointer(h, from, to);
    }

    fn release_at(h: &mut TestHarness, at: Pos2) {
        h.drop_at(at);
        h.step();
        h.step();
    }

    /// A clip of `length` of a video (with sound: `audio`) from 0 on the lowest track,
    /// selected.
    pub(crate) fn media_clip(h: &mut TestHarness, length: Time, audio: bool) -> ClipId {
        let a = app(h);
        let source = ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: audio.then_some(1),
        };
        let clip = Clip::new(Time::ZERO, length, source, Time::ZERO, Some(length));
        let id = a
            .doc
            .editor
            .apply("Setup", |p| p.timeline.insert_clip(0, clip))
            .unwrap();
        a.state.selection = vec![id];
        h.run();
        id
    }

    /// Clicks at `at`: the press and the release in frames of their own.
    pub(crate) fn click_at(h: &mut TestHarness, at: Pos2) {
        h.hover_at(at);
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
        h.run();
    }

    /// Double-clicks at `at`. The frames run on an explicit clock 20 ms apart (a step
    /// normally takes longer than the double-click delay); the steps before let earlier
    /// clicks expire.
    pub(crate) fn double_click_at(h: &mut TestHarness, at: Pos2) {
        h.hover_at(at);
        for _ in 0..3 {
            h.step();
        }
        let start = h.ctx.input(|i| i.time);
        let mut frame = 0;
        for _ in 0..2 {
            for pressed in [true, false] {
                frame += 1;
                h.input_mut().time = Some(start + frame as f64 * 0.02);
                h.event(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
                h.step();
            }
        }
        h.input_mut().time = None;
        h.step();
    }

    /// Clicks into the number field labelled `label`, replaces its text by `text` and
    /// presses Enter.
    pub(crate) fn type_into(h: &mut TestHarness, label: &str, text: &str) {
        use egui_kittest::kittest::Queryable;
        let field = h
            .get_by_role_and_label(egui::accesskit::Role::SpinButton, label)
            .rect()
            .center();
        click_at(h, field);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text(text.into()));
        h.step();
        h.key_press(Key::Enter);
        h.run();
    }

    /// A screen recording with a microphone and the system audio.
    fn recording(id: MediaId) -> MediaItem {
        let audio = |index, title: &str| AudioStreamInfo {
            index,
            sample_rate: 48_000,
            channels: 2,
            codec: "aac".into(),
            bit_rate: None,
            title: Some(title.into()),
        };
        MediaItem {
            id,
            path: PathBuf::from("Recording.mkv"),
            name: "Recording.mkv".into(),
            info: MediaInfo {
                duration: secs(3.0),
                container: "matroska,webm".into(),
                video: vec![VideoStreamInfo {
                    index: 0,
                    width: 1280,
                    height: 720,
                    frame_rate: Some(FrameRate::FPS_30),
                    codec: "h264".into(),
                    pixel_format: "yuv420p".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: Some(stream_title::SCREEN.into()),
                }],
                audio: vec![
                    audio(1, stream_title::MICROPHONE),
                    audio(2, stream_title::SYSTEM_AUDIO),
                ],
                file_size: 1,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        }
    }

    #[test]
    fn a_preview_time_shows_its_frame_without_moving_the_playhead() {
        let mut h = harness();
        shape_on_timeline(&mut h);
        let a = app(&mut h);
        a.state.preview_time = Some(secs(4.0));
        h.step();
        let a = app(&mut h);
        assert_eq!(
            a.player.position(),
            secs(4.0),
            "the player shows the preview"
        );
        assert_eq!(a.shown_time(), secs(4.0));
        assert_eq!(a.state.playhead, secs(2.5), "the playhead stays");
        h.step();
        let a = app(&mut h);
        assert_eq!(a.state.playhead, secs(2.5));
        a.state.preview_time = None;
        h.step();
        let a = app(&mut h);
        assert_eq!(a.player.position(), secs(2.5), "back at the playhead");
        assert_eq!(a.shown_time(), secs(2.5));
    }

    /// A recording's screen picture, microphone and system audio clips, in sync on
    /// three tracks.
    fn placed_recording(a: &mut EditorApp) -> [ClipId; 3] {
        let media = MediaId(1);
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(media));
                Ok(())
            })
            .unwrap();
        a.place_recording(media, None);
        // These fixtures start in the editor after skipping the recording layout.
        // The post-recording dialog has its own end-to-end UI scenario.
        a.state.quick_layout = None;
        let [screen, voice, system] = a.state.selection[..] else {
            panic!(
                "screen, voice and system audio clips: {:?}",
                a.state.selection
            );
        };
        [screen, voice, system]
    }

    /// The video and audio stream a clip plays.
    fn streams(a: &EditorApp, id: ClipId) -> (Option<usize>, Option<usize>) {
        match a.project().timeline.clip(id).unwrap().source {
            ClipSource::Media {
                video_stream,
                audio_stream,
                ..
            } => (video_stream, audio_stream),
            _ => panic!("media clip expected"),
        }
    }

    #[test]
    fn each_recorded_source_gets_its_own_named_clip_and_track() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let (screen_media, camera_media) = (MediaId(1), MediaId(2));
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(screen_media));
                p.media.push(webcam(camera_media));
                Ok(())
            })
            .unwrap();
        a.place_recording(screen_media, Some(camera_media));
        let [screen, voice, system, camera] = a.state.selection[..] else {
            panic!("four parts: {:?}", a.state.selection);
        };
        assert_eq!(streams(&a, screen), (Some(0), None), "the screen picture");
        assert_eq!(streams(&a, voice), (None, Some(1)), "the microphone");
        assert_eq!(streams(&a, system), (None, Some(2)), "the system audio");
        assert_eq!(streams(&a, camera), (Some(0), None), "the webcam picture");
        let timeline = &a.project().timeline;
        let track = |id| timeline.find(id).unwrap().track;
        assert_eq!(
            [screen, voice, system, camera].map(track),
            [0, 1, 2, 3],
            "one track per source, the webcam on top"
        );
        let names = |id| {
            (
                timeline.clip(id).unwrap().name.clone(),
                timeline.tracks[track(id)].name.clone(),
            )
        };
        // A new project's blank tracks are named after their parts too; the clips keep
        // showing their file names.
        for (id, key) in [
            (screen, "recording-part-screen"),
            (voice, "recording-part-microphone"),
            (system, "recording-part-system-audio"),
            (camera, "recording-part-camera"),
        ] {
            assert_eq!(names(id), (None, Some(ct_i18n::tr(key))));
        }
        let first = timeline.clip(screen).unwrap();
        assert!(first.link.is_some());
        for id in [voice, system, camera] {
            let clip = timeline.clip(id).unwrap();
            assert_eq!((clip.link, clip.edit_link), (first.link, None));
            assert_eq!((clip.start, clip.source_in), (first.start, first.source_in));
            assert!(clip.markers.is_empty());
        }
        assert_eq!(a.state.playhead, first.start);
        assert!(a.state.quick_layout.is_some(), "the layout step follows");
        // A click selects one part alone, which keeps its single-clip tools (canvas
        // handles, crop, cursor editing) available.
        ui::clip_links::select(&mut a, camera, false);
        ui::clip_links::sync_selection(&mut a);
        assert_eq!(a.state.selection, [camera]);
        // One undo step takes every part away again; the media stays.
        a.doc.editor.undo();
        assert!(a.project().timeline.all_clip_ids().is_empty());
        assert_eq!(a.project().media.len(), 2);
    }

    #[test]
    fn the_next_recording_uses_the_tracks_named_after_its_parts() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let (first, second, camera_media) = (MediaId(1), MediaId(3), MediaId(2));
        // The second recording has no microphone.
        let mut without_voice = recording(second);
        without_voice.info.audio.remove(0);
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(first));
                p.media.push(webcam(camera_media));
                p.media.push(without_voice);
                Ok(())
            })
            .unwrap();
        a.place_recording(first, Some(camera_media));
        let placed = a.state.selection.clone();
        a.state.quick_layout = None;
        let tracks = a.project().timeline.tracks.len();
        a.place_recording(second, Some(camera_media));
        let timeline = &a.project().timeline;
        let track = |id| timeline.find(id).unwrap().track;
        let [screen, system, camera] = a.state.selection[..] else {
            panic!("three parts: {:?}", a.state.selection);
        };
        assert_eq!(timeline.tracks.len(), tracks, "no new tracks");
        assert_eq!(track(screen), track(placed[0]));
        assert_eq!(track(system), track(placed[2]), "the system audio track");
        assert_eq!(
            track(camera),
            track(placed[3]),
            "the free microphone track is not taken by the webcam"
        );
        assert_eq!(
            timeline.clip(screen).unwrap().start,
            timeline.clip(placed[0]).unwrap().end()
        );
    }

    /// Whether every clip at `t` plays the media time the lowest one shows there.
    fn plays_in_sync_at(a: &EditorApp, t: f64) -> bool {
        let at = secs(t);
        let clips: Vec<_> = a
            .project()
            .timeline
            .tracks
            .iter()
            .filter_map(|track| track.clip_at(at))
            .collect();
        clips.len() > 1
            && clips
                .iter()
                .all(|clip| clip.source_time(at) == clips[0].source_time(at))
    }

    #[test]
    fn unlink_stays_available_on_placed_parts_and_on_clips_that_only_share_a_group() {
        let ctx = Context::default();
        let mut a = EditorApp::new(&ctx, settings(), None, None);
        let [screen, ..] = placed_recording(&mut a);
        a.state.selection = vec![screen];
        assert!(ui::clip_links::can_unlink(&a));
        // Two colors on one clock sharing a sync group (no link), as a file may hold them.
        let colors = a
            .doc
            .editor
            .apply("Setup", |p| -> EditResult<Vec<ClipId>> {
                let timeline = &mut p.timeline;
                let color = Clip::new(
                    secs(100.0),
                    secs(1.0),
                    ClipSource::Color([0; 4]),
                    Time::ZERO,
                    None,
                );
                let ids = vec![
                    timeline.insert_clip(0, color.clone())?,
                    timeline.insert_clip(1, color)?,
                ];
                let group = timeline.new_sync_group_id();
                for id in &ids {
                    let at = timeline.find(*id).unwrap();
                    timeline.tracks[at.track].clips[at.index].sync_group = Some(group);
                }
                Ok(ids)
            })
            .unwrap();
        a.state.selection = vec![colors[0]];
        assert!(ui::clip_links::can_unlink(&a));
        a.execute(&ctx, Action::UnlinkSelection);
        let timeline = &a.project().timeline;
        for id in colors {
            assert_eq!(timeline.clip(id).unwrap().sync_group, None);
        }
    }

    #[test]
    fn edits_of_a_clicked_part_take_the_whole_recording_along() {
        let ctx = Context::default();
        let mut a = EditorApp::new(&ctx, settings(), None, None);
        let [screen, voice, system] = placed_recording(&mut a);
        // A click selects the screen picture alone.
        ui::clip_links::select(&mut a, screen, false);
        ui::clip_links::sync_selection(&mut a);
        assert_eq!(a.state.selection, [screen]);
        a.state.playhead = secs(2.0);
        a.execute(&ctx, Action::Split);
        let lowest = |a: &EditorApp, index: usize| a.project().timeline.tracks[0].clips[index].id;
        let right = lowest(&a, 1);
        assert_eq!(
            a.project().timeline.all_clip_ids().len(),
            6,
            "every part cut"
        );
        // Faster right half, then faster left half: each takes its own sounds along.
        a.state.selection = vec![right];
        a.execute(&ctx, Action::SpeedUp);
        assert!(plays_in_sync_at(&a, 2.2), "right half");
        a.state.selection = vec![screen];
        a.execute(&ctx, Action::SpeedUp);
        let left_end = a.project().timeline.clip(screen).unwrap().end();
        for t in [0.5, left_end.as_seconds() + 0.1] {
            assert!(plays_in_sync_at(&a, t), "{t} s");
        }
        // Ripple deleting the left half moves the right one back as a whole.
        a.execute(&ctx, Action::RippleDelete);
        assert!(a.project().timeline.clip(voice).is_none());
        assert!(a.project().timeline.clip(system).is_none());
        assert_eq!(a.project().timeline.clip(right).unwrap().start, Time::ZERO);
        assert!(plays_in_sync_at(&a, 0.1));
        // Deleting the clicked picture deletes its sounds too; one undo brings all back.
        a.state.selection = vec![right];
        a.execute(&ctx, Action::Delete);
        assert!(a.project().timeline.all_clip_ids().is_empty());
        a.execute(&ctx, Action::Undo);
        assert_eq!(a.project().timeline.all_clip_ids().len(), 3);
    }

    #[test]
    fn live_edits_from_the_start_never_add_up() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let [screen, voice, system] = placed_recording(&mut a);
        let before = a.project().clone();
        let speed = |a: &mut EditorApp, factor: f64| {
            a.edit_project_live_from_start(egui::Id::new("speed"), "Change speed", |p| {
                let group = ui::speed::with_partners(&p.timeline, &[screen]);
                assert_eq!(
                    group,
                    [screen, voice, system],
                    "the microphone and the system audio go along"
                );
                p.timeline.set_speed(
                    &group,
                    ct_model::Speed::from_factor(factor),
                    Some(FrameRate::FPS_30),
                )
            });
        };
        speed(&mut a, 3.0);
        for id in [voice, system] {
            assert_eq!(a.project().timeline.clip(id).unwrap().duration, secs(1.0));
        }
        // Back at normal speed nothing is left of the steps in between.
        speed(&mut a, 0.7);
        speed(&mut a, 1.0);
        assert_eq!(a.project(), &before);
        speed(&mut a, 0.7);
        speed(&mut a, 2.0);
        let clip = a.project().timeline.clip(screen).unwrap();
        assert_eq!((clip.speed.factor(), clip.duration), (2.0, secs(1.5)));
        // All of it is one undo step.
        a.finish_live_edit();
        a.doc.editor.undo();
        assert_eq!(a.project(), &before);
    }

    /// The labels of all undo steps, the latest first (they are undone).
    fn undo_labels(a: &mut EditorApp) -> Vec<String> {
        a.finish_live_edit();
        let mut labels = Vec::new();
        while let Some(label) = a.doc.editor.undo_label().map(str::to_owned) {
            labels.push(label);
            a.doc.editor.undo();
        }
        labels
    }

    #[test]
    fn a_live_edit_belongs_to_the_control_that_began_it() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let [screen, ..] = placed_recording(&mut a);
        let x = |a: &EditorApp| {
            a.project()
                .timeline
                .clip(screen)
                .unwrap()
                .transform
                .position
                .value[0]
        };
        let speed = |a: &EditorApp| a.project().timeline.clip(screen).unwrap().speed.factor();
        let set_speed = |a: &mut EditorApp, control: &str, factor: f64| {
            a.edit_project_live_from_start(egui::Id::new(control), "Change speed", |p| {
                let group = ui::speed::with_partners(&p.timeline, &[screen]);
                p.timeline.set_speed(
                    &group,
                    ct_model::Speed::from_factor(factor),
                    Some(FrameRate::FPS_30),
                )
            });
        };
        a.edit_clip_live("Change property", screen, |c| {
            c.transform.position.value[0] = 50.0;
        });
        // A speed typed next starts from the project with the typed X.
        set_speed(&mut a, "speed field", 2.0);
        set_speed(&mut a, "speed field", 3.0);
        assert_eq!((x(&a), speed(&a)), (50.0, 3.0));
        // Another control: the typed speed stays too.
        set_speed(&mut a, "fit to", 1.5);
        assert_eq!((x(&a), speed(&a)), (50.0, 1.5));
        // A clip property after it builds on the speed.
        a.edit_clip_live("Change property", screen, |c| {
            c.transform.position.value[0] = 70.0;
        });
        assert_eq!((x(&a), speed(&a)), (70.0, 1.5));
        assert_eq!(
            undo_labels(&mut a)[..4],
            [
                "Change property",
                "Change speed",
                "Change speed",
                "Change property"
            ]
        );
    }

    #[test]
    fn a_length_typed_after_shift_tab_keeps_the_value_typed_before() {
        use egui_kittest::kittest::Queryable;
        let mut h = harness();
        let id = media_clip(&mut h, secs(6.0), false);
        // X of the position, typed; Shift+Tab goes back to Fit to of the Speed section.
        let x = h
            .get_all_by(|n| {
                n.role() == egui::accesskit::Role::SpinButton
                    && n.value().as_deref() == Some("0 px")
            })
            .next()
            .unwrap()
            .rect()
            .center();
        click_at(&mut h, x);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text("50".into()));
        h.step();
        h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
        h.step();
        h.step();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text("3".into()));
        h.step();
        h.key_press(Key::Enter);
        h.run();
        let a = app(&mut h);
        let clip = a.project().timeline.clip(id).unwrap();
        assert_eq!(clip.duration, secs(3.0), "the typed length");
        assert_eq!(clip.transform.position.value[0], 50.0, "the typed X stays");
        assert_eq!(
            undo_labels(a),
            ["Change speed", "Change property", "Setup"],
            "an undo step each"
        );
    }

    #[test]
    fn a_speed_typed_after_the_pitch_keeps_the_pitch() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::Queryable;
        let mut h = harness();
        let id = media_clip(&mut h, secs(10.0), true);
        // The focus moves from field to field without a click (assistive technology).
        h.get_by(|n| n.role() == Role::SpinButton && n.value().as_deref() == Some("0 st"))
            .focus();
        h.run();
        h.event(egui::Event::Text("3".into()));
        h.run();
        assert_eq!(
            app(&mut h).project().timeline.clip(id).unwrap().audio.pitch,
            3.0
        );
        h.get_by_role_and_label(Role::SpinButton, "Speed").focus();
        h.run();
        h.event(egui::Event::Text("2".into()));
        h.run();
        h.key_press(Key::Enter);
        h.run();
        let a = app(&mut h);
        let clip = a.project().timeline.clip(id).unwrap();
        assert_eq!(clip.speed, ct_model::Speed::from_factor(2.0));
        assert_eq!(clip.audio.pitch, 3.0, "the typed pitch stays");
        assert_eq!(undo_labels(a), ["Change speed", "Change pitch", "Setup"]);
    }

    #[test]
    fn playing_during_an_edge_drag_starts_at_the_playhead() {
        let mut h = harness();
        media_clip(&mut h, secs(10.0), false);
        let a = app(&mut h);
        a.state.timeline.snapping = false;
        a.state.playhead = secs(2.0);
        a.state.timeline.request_fit();
        h.run();
        let a = app(&mut h);
        let count = a.project().timeline.tracks.len();
        let edge = a.state.timeline.screen_pos(secs(10.0), 0, count) - egui::vec2(3.0, 0.0);
        let to = edge - egui::vec2(150.0, 0.0);
        press_and_drag(&mut h, edge, to);
        let a = app(&mut h);
        let shown = a
            .state
            .preview_time
            .expect("the frame under the edge is shown");
        assert!(shown > secs(5.0), "{shown:?}");
        h.key_press(Key::Space);
        h.step();
        h.step();
        let a = app(&mut h);
        assert!(a.player.is_playing());
        let played = a.state.playhead;
        assert!(
            played >= secs(2.0) && played < shown,
            "plays from the playhead: {played:?}"
        );
        release_at(&mut h, to);
        let a = app(&mut h);
        assert!(a.state.playhead >= played && a.state.playhead < shown);
        a.player.pause();
    }

    #[test]
    fn undoing_speed_of_range_brings_its_range_back() {
        let ctx = Context::default();
        let mut a = EditorApp::new(&ctx, settings(), None, None);
        placed_recording(&mut a);
        let range = (secs(1.0), secs(2.0));
        a.state.timeline.range = Some(range);
        a.execute(&ctx, Action::SpeedUp);
        let faster = (secs(1.0), secs(1.5));
        assert_eq!(a.state.timeline.range, Some(faster));
        a.execute(&ctx, Action::Undo);
        assert_eq!(a.state.timeline.range, Some(range), "undo");
        a.execute(&ctx, Action::Redo);
        assert_eq!(a.state.timeline.range, Some(faster), "redo");
        // Faster once more, then Undo: back at the range the second one began with.
        a.execute(&ctx, Action::SpeedUp);
        let fastest = a.state.timeline.range.unwrap();
        assert!(fastest.1 < faster.1, "{fastest:?}");
        a.execute(&ctx, Action::Undo);
        assert_eq!(a.state.timeline.range, Some(faster));
        a.execute(&ctx, Action::Undo);
        assert_eq!(a.state.timeline.range, Some(range));
        // Other steps leave the range alone.
        a.state.timeline.range = None;
        a.execute(&ctx, Action::Undo);
        assert_eq!(a.state.timeline.range, None);
    }

    #[test]
    fn long_range_speed_history_restores_the_earliest_selection() {
        let ctx = Context::default();
        let mut app = EditorApp::new(&ctx, settings(), None, None);
        placed_recording(&mut app);
        app.state.timeline.range = Some((secs(1.0), secs(2.0)));
        let original = app.project().clone();
        let mut ranges = Vec::new();
        for index in 0..256 {
            let before = app.state.timeline.range;
            app.execute(
                &ctx,
                if index % 2 == 0 {
                    Action::SpeedUp
                } else {
                    Action::SlowDown
                },
            );
            let after = app.state.timeline.range;
            assert_ne!(before, after);
            ranges.push((before, after));
        }
        for (before, _) in ranges.iter().rev() {
            app.execute(&ctx, Action::Undo);
            assert_eq!(app.state.timeline.range, *before);
        }
        assert_eq!(app.project(), &original);
        for (_, after) in ranges {
            app.execute(&ctx, Action::Redo);
            assert_eq!(app.state.timeline.range, after);
        }
    }

    #[test]
    fn speed_commands_take_in_sync_clips_along() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let [screen, voice, system] = placed_recording(&mut a);
        let speeds = |a: &EditorApp| {
            [screen, voice, system].map(|id| a.project().timeline.clip(id).unwrap().speed.factor())
        };
        a.state.selection = vec![screen];
        assert!(a.is_enabled(Action::SpeedUp) && !a.is_enabled(Action::NormalSpeed));
        a.execute(&Context::default(), Action::SpeedUp);
        assert_eq!(speeds(&a), [1.25; 3]);
        // Selecting several steps once, not twice.
        a.state.selection = vec![screen, voice];
        a.execute(&Context::default(), Action::SpeedUp);
        assert_eq!(speeds(&a), [1.5; 3]);
        a.execute(&Context::default(), Action::SlowDown);
        assert_eq!(speeds(&a), [1.25; 3]);
        a.state.selection = vec![system];
        assert!(a.is_enabled(Action::NormalSpeed));
        a.execute(&Context::default(), Action::NormalSpeed);
        assert_eq!(speeds(&a), [1.0; 3]);
        // With a range, Faster plays the range twice as fast on all tracks.
        a.state.timeline.range = Some((secs(1.0), secs(2.0)));
        a.execute(&Context::default(), Action::SpeedUp);
        assert_eq!(a.state.timeline.range, Some((secs(1.0), secs(1.5))));
        for track in [0, 1, 2] {
            let clips = &a.project().timeline.tracks[track].clips;
            assert_eq!(clips[1].speed.factor(), 2.0, "track {track}");
        }
        // Holding the last frame of the screen pauses its microphone.
        a.state.timeline.range = None;
        a.state.selection = vec![screen];
        a.execute(&Context::default(), Action::HoldLastFrame);
        let [still] = a.state.selection[..] else {
            panic!("the still is selected: {:?}", a.state.selection);
        };
        let still = a.project().timeline.clip(still).unwrap();
        assert!(still.is_still());
        assert_eq!(
            still.duration,
            ui::speed::SpeedUiState::default().freeze_length
        );
    }

    #[test]
    fn freezing_needs_a_video_at_the_playhead() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        assert!(!a.is_enabled(Action::FreezeFrame), "no video clip at all");
        let [screen, ..] = placed_recording(&mut a);
        assert!(a.is_enabled(Action::FreezeFrame));
        a.state.playhead = secs(10.0);
        a.execute(&Context::default(), Action::FreezeFrame);
        let notice = a.state.notice.take().expect("a notice");
        assert_eq!(notice.text, ct_i18n::tr("freeze-no-video"));
        assert!(!notice.is_error);
        a.state.playhead = secs(1.0);
        a.execute(&Context::default(), Action::FreezeFrame);
        assert!(a.state.notice.is_none());
        let [still] = a.state.selection[..] else {
            panic!("the still is selected: {:?}", a.state.selection);
        };
        assert!(a.project().timeline.clip(still).unwrap().is_still());
        assert_eq!(a.project().timeline.clip(screen).unwrap().end(), secs(1.0));
    }

    #[test]
    fn an_annotation_past_the_last_tick_leaves_selection_and_history_intact() {
        let mut a = EditorApp::new_without_playback(&Context::default(), settings(), None, None);
        let shape = presets(Category::Shapes)[0].clone();
        let selected = a.add_annotation(shape.clone(), None, Time::ZERO).unwrap();
        let before = a.project().clone();
        let undo = a.doc.editor.undo_id();
        assert_eq!(
            a.add_annotation(shape, None, Time::from_ticks(i64::MAX - 1)),
            None
        );
        assert_eq!(a.project(), &before);
        assert_eq!(a.state.selection, vec![selected]);
        assert_eq!(a.doc.editor.undo_id(), undo);
        assert!(a.state.notice.is_some());
    }

    #[test]
    fn speeds_out_of_range_have_their_own_message() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        a.notify_edit_error(&EditError::SpeedOutOfRange);
        let text = a.state.notice.take().unwrap().text;
        assert_eq!(text, ct_i18n::tr("edit-error-speed"));
        assert_ne!(text, ct_i18n::tr("edit-error-generic"));
    }

    #[test]
    fn undo_and_redo_are_unavailable_during_drags() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let shape = presets(Category::Shapes)[0].clone();
        let id = a.add_annotation(shape, None, Time::ZERO).unwrap();
        a.edit("Add marker", |p| Ok(p.timeline.add_marker(Time::ZERO, "")));
        a.doc.editor.undo();
        assert!(a.is_enabled(Action::Undo) && a.is_enabled(Action::Redo));

        // A live edit that has not changed anything yet keeps the redo.
        a.edit_clip_live("Edit annotation", id, |_| {});
        assert!(a.is_enabled(Action::Redo));
        // Typing becomes an undo step of its own, which leaves nothing to redo.
        a.edit_clip_live("Edit annotation", id, |c| c.name = Some("typed".into()));
        assert!(a.is_enabled(Action::Undo));
        assert!(!a.is_enabled(Action::Redo), "redo while typing");

        // The same live edit while a button is held is a drag: no undo or redo.
        a.pointer_down = true;
        assert!(a.is_dragging_edit());
        assert!(!a.is_enabled(Action::Undo), "undo during a drag");
        assert!(!a.is_enabled(Action::Redo), "redo during a drag");
        // Holding a button without a live edit is no drag.
        a.finish_live_edit();
        assert!(!a.is_dragging_edit());
        assert!(a.is_enabled(Action::Undo));
    }

    #[test]
    fn opening_a_project_tells_about_missing_effect_files() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let mut project = Project::default();
        let gone = std::env::temp_dir().join(format!("ct-gone-{}", std::process::id()));
        project.settings.watermark = Some(ct_model::project::Watermark {
            path: gone.join("logo.png"),
            ..Default::default()
        });
        a.load_document(Document::new(project, None));
        let notice = a.state.notice.as_ref().expect("a notice");
        assert!(notice.is_error);
        assert!(notice.text.contains("1 effect file"), "{}", notice.text);
    }

    #[test]
    fn the_microphone_of_a_recording_does_not_go_onto_ducked_music() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let media = MediaId(1);
        let clip = |from: f64, to: f64| {
            Clip::new(
                secs(from),
                secs(to - from),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            )
        };
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(media));
                p.timeline.insert_clip(0, clip(0.0, 10.0)).unwrap();
                // Background music on track 1, ending before the timeline does.
                p.timeline.add_track(1);
                p.timeline.insert_clip(1, clip(0.0, 8.0)).unwrap();
                p.timeline.tracks[1].ducking = Some(Default::default());
                p.timeline.tracks[1].volume = 0.3;
                Ok(())
            })
            .unwrap();
        a.place_recording(media, None);
        let timeline = &a.project().timeline;
        let [_, voice, system] = a.state.selection[..] else {
            panic!(
                "screen, voice and system audio clips: {:?}",
                a.state.selection
            );
        };
        for id in [voice, system] {
            let track = &timeline.tracks[timeline.find(id).unwrap().track];
            assert!(track.ducking.is_none(), "the recording is ducked itself");
            assert_eq!(track.volume, 1.0);
        }
    }

    #[test]
    fn recordings_skip_muted_and_hidden_tracks() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let media = MediaId(1);
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(media));
                p.timeline.add_track(2);
                p.timeline.tracks[1].muted = true;
                p.timeline.tracks[2].hidden = true;
                Ok(())
            })
            .unwrap();
        a.place_recording(media, None);
        let timeline = &a.project().timeline;
        let [screen, voice, system] = a.state.selection[..] else {
            panic!(
                "screen, voice and system audio clips: {:?}",
                a.state.selection
            );
        };
        assert_eq!(timeline.find(screen).unwrap().track, 0);
        let track = timeline.find(voice).unwrap().track;
        assert_eq!(track, 1, "a new track above the screen");
        let track = timeline.find(system).unwrap().track;
        assert_eq!(track, 2, "a new track above the microphone");
        assert_eq!(timeline.tracks.len(), 5);
        assert!(timeline.tracks[3].muted && timeline.tracks[4].hidden);
    }

    /// A webcam file as the recorder writes it next to a recording.
    fn webcam(id: MediaId) -> MediaItem {
        let mut item = recording(id);
        item.path = PathBuf::from("Recording.webcam.mkv");
        item.info.audio.clear();
        item.info.video[0].title = Some(stream_title::WEBCAM.into());
        item
    }

    #[test]
    fn a_webcam_file_without_a_length_is_placed_with_a_notice() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let (screen_media, camera_media) = (MediaId(1), MediaId(2));
        let mut camera = webcam(camera_media);
        camera.name = "Recording.webcam.mkv".into();
        camera.info.duration = Time::ZERO;
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(screen_media));
                p.media.push(camera);
                Ok(())
            })
            .unwrap();
        a.place_recording(screen_media, Some(camera_media));
        assert_eq!(a.state.selection.len(), 4, "the whole recording");
        assert!(a.state.quick_layout.is_some());
        let notice = a.state.notice.as_ref().expect("a notice");
        assert!(
            notice.text.contains("Recording.webcam.mkv"),
            "{}",
            notice.text
        );
        // Only the webcam part got an assumed length: the notice says how to shorten it
        // alone, as `recording_placement` tests the edit itself.
        assert_eq!(
            notice.text,
            ct_i18n::tr!(
                "recording-length-unknown-part",
                files = "Recording.webcam.mkv"
            )
        );
    }

    #[test]
    fn cut_with_an_unresolved_nested_source_preserves_the_previous_clipboard_and_history() {
        let ctx = Context::default();
        let mut app = EditorApp::new_without_playback(&ctx, settings(), None, None);
        let (good, bad) = app
            .edit("Set up", |p| {
                let color = Clip::new(
                    Time::ZERO,
                    secs(1.0),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                );
                let good = p.timeline.insert_clip(0, color.clone())?;
                let mut masked = color;
                masked.start = secs(2.0);
                masked.effects.matte = Some(ct_model::matte::Matte {
                    source: ct_model::matte::MatteSource::Media(MediaId(77)),
                    mode: Default::default(),
                });
                let missing = p.timeline.insert_clip(0, masked)?;
                Ok((good, p.timeline.group_clips(&[missing])?))
            })
            .unwrap();
        app.set_selection(vec![good]);
        app.execute(&ctx, Action::Copy);
        let clipboard = app.state.clipboard.clone().unwrap();
        let before = app.root_project().clone();
        let history = app.doc.editor.undo_id();
        app.set_selection(vec![bad]);
        for range in [None, Some((secs(2.0), secs(3.0)))] {
            app.state.timeline.range = range;
            for action in [Action::Copy, Action::Cut] {
                app.execute(&ctx, action);
                assert!(app.state.notice.as_ref().unwrap().is_error);
                assert_eq!(app.root_project(), &before);
                assert_eq!(app.doc.editor.undo_id(), history);
                assert_eq!(app.state.timeline.range, range);
                assert_eq!(app.state.clipboard.as_ref(), Some(&clipboard));
                assert_eq!(app.state.selection, [bad]);
            }
        }
    }

    #[test]
    fn paste_keeps_an_external_mask_in_its_timeline_and_rejects_a_foreign_group_track() {
        use ct_model::matte::{Matte, MatteSource};
        let ctx = Context::default();
        let mut app = EditorApp::new_without_playback(&ctx, settings(), None, None);
        let (id, group) = app
            .edit("Set up", |p| {
                let mask = p.timeline.tracks[0].id;
                let mut clip = Clip::new(
                    Time::ZERO,
                    secs(1.0),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                );
                clip.effects.matte = Some(Matte {
                    source: MatteSource::Track(mask),
                    mode: Default::default(),
                });
                let fg = p.timeline.insert_clip(1, clip)?;
                let child = ct_model::Timeline::with_tracks(2);
                assert_eq!(child.tracks[0].id, mask);
                let group = p.timeline.insert_clip(
                    0,
                    Clip::new(
                        secs(5.0),
                        secs(1.0),
                        ClipSource::Group(Box::new(ct_model::Group::new(child))),
                        Time::ZERO,
                        Some(secs(1.0)),
                    ),
                )?;
                Ok((fg, group))
            })
            .unwrap();
        app.set_selection(vec![id]);
        app.execute(&ctx, Action::Copy);
        app.state.playhead = secs(2.0);
        app.state.focused_track = 1;
        app.execute(&ctx, Action::Paste);
        let paste = app.state.selection[0];
        assert_ne!(id, paste);
        assert_eq!(
            app.project().timeline.clip(id).unwrap().effects.matte,
            app.project().timeline.clip(paste).unwrap().effects.matte
        );
        ui::groups::navigate(&mut app, vec![group]);
        let before = app.root_project().clone();
        let history = app.doc.editor.undo_id();
        app.execute(&ctx, Action::Paste);
        assert!(app.state.notice.as_ref().unwrap().is_error);
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), history);
    }

    #[test]
    fn cut_cleanup_then_paste_restores_nested_media_and_matte_in_one_undo() {
        let ctx = Context::default();
        let mut app = EditorApp::new_without_playback(&ctx, settings(), None, None);
        let dir = tempfile::tempdir().unwrap();
        let group = app
            .edit("Setup", |p| {
                for id in [MediaId(1), MediaId(2)] {
                    let mut item = recording(id);
                    item.path = dir.path().join(format!("source-{}.mkv", id.0));
                    p.media.push(item);
                }
                let mut clip = Clip::new(
                    Time::ZERO,
                    secs(1.0),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: Some(0),
                        audio_stream: None,
                    },
                    Time::ZERO,
                    Some(secs(3.0)),
                );
                clip.effects.matte = Some(ct_model::matte::Matte {
                    source: ct_model::matte::MatteSource::Media(MediaId(2)),
                    mode: Default::default(),
                });
                let clip = p.timeline.insert_clip(0, clip)?;
                p.timeline.group_clips(&[clip])
            })
            .unwrap();
        app.set_selection(vec![group]);
        app.execute(&ctx, Action::Cut);
        app.execute(&ctx, Action::RemoveUnusedMedia);
        assert!(app.project().media.is_empty());
        // Another import on a different history branch occupies a copied ID.
        app.edit("Other source", |p| {
            p.media.push(recording(MediaId(1)));
            Ok(())
        })
        .unwrap();
        let before = app.project().clone();
        app.execute(&ctx, Action::Paste);
        assert_eq!(app.project().media.len(), 3);
        app.project().validate_media_references().unwrap();
        let used = app.project().used_media_ids();
        assert_eq!(used.len(), 2);
        assert!(!used.contains(&MediaId(1)));
        assert!(used.iter().all(|id| {
            app.project()
                .media(*id)
                .unwrap()
                .path
                .starts_with(dir.path())
        }));
        let saved = dir.path().join("pasted.ctproj");
        app.doc.save_as(&saved).unwrap();
        let reopened = Project::load(&saved).unwrap();
        reopened.validate_media_references().unwrap();
        assert_eq!(reopened.used_media_ids(), used);
        app.execute(&ctx, Action::Undo);
        assert_eq!(app.project(), &before);
        app.execute(&ctx, Action::Redo);
        app.state.playhead = secs(3.0);
        app.execute(&ctx, Action::Paste);
        assert_eq!(app.project().media.len(), 3);
    }

    #[test]
    fn rejected_range_edits_preserve_the_clipboard_range_and_transport() {
        let ctx = Context::default();
        let mut app = EditorApp::new_without_playback(&ctx, settings(), None, None);
        let ids = app
            .edit("Linked clips", |p| {
                let mut ids = vec![];
                for index in 0..2 {
                    ids.push(p.timeline.insert_clip(
                        index,
                        Clip::new(
                            Time::ZERO,
                            secs(2.0),
                            ClipSource::Color([255; 4]),
                            Time::ZERO,
                            None,
                        ),
                    )?);
                }
                p.timeline.link_clips(&ids)?;
                Ok(ids)
            })
            .unwrap();
        app.set_selection(ids);
        app.execute(&ctx, Action::Copy);
        let clipboard = app.state.clipboard.clone().unwrap();
        app.edit("Lock", |p| {
            p.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
        let before = app.project().clone();
        let range = Some((secs(0.5), secs(1.0)));
        app.state.timeline.range = range;
        app.seek_timeline(secs(1.5));
        let undo = app.doc.editor.undo_id();
        for action in [Action::Cut, Action::Delete, Action::RippleDelete] {
            app.execute(&ctx, action);
            assert_eq!(app.project(), &before);
            assert_eq!(app.doc.editor.undo_id(), undo);
            assert_eq!(app.state.clipboard.as_ref(), Some(&clipboard));
            assert_eq!(app.state.timeline.range, range, "{action:?}");
            assert_eq!(app.state.playhead, secs(1.5));
            assert_eq!(app.player.position(), secs(1.5));
        }
    }

    #[test]
    fn a_recording_copied_from_its_webcam_pastes_on_the_webcam_track() {
        let ctx = Context::default();
        let mut a = EditorApp::new(&ctx, settings(), None, None);
        let (screen_media, camera_media) = (MediaId(1), MediaId(2));
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(screen_media));
                p.media.push(webcam(camera_media));
                Ok(())
            })
            .unwrap();
        a.place_recording(screen_media, Some(camera_media));
        a.state.quick_layout = None;
        let camera = *a.state.selection.last().unwrap();
        let track = a.project().timeline.find(camera).unwrap().track;
        assert_eq!(track, 3, "the top part");
        // A click on the webcam selects it and focuses its track.
        ui::clip_links::select(&mut a, camera, false);
        ui::clip_links::sync_selection(&mut a);
        a.state.focused_track = track;
        a.state.playhead = secs(30.0);
        a.execute(&ctx, Action::Copy);
        a.execute(&ctx, Action::Paste);
        let timeline = &a.project().timeline;
        assert_eq!(timeline.all_clip_ids().len(), 8, "a second recording");
        let tracks: Vec<usize> = a
            .state
            .selection
            .iter()
            .map(|id| timeline.find(*id).unwrap().track)
            .collect();
        assert_eq!(tracks, [3, 4, 5, 6]);
        assert!(plays_in_sync_at(&a, 31.0));
    }

    #[test]
    fn the_webcam_becomes_a_picture_in_picture_in_the_same_step() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let (screen_media, camera_media) = (MediaId(1), MediaId(2));
        let color = Clip::new(
            Time::ZERO,
            secs(2.0),
            ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(screen_media));
                p.media.push(webcam(camera_media));
                p.timeline.insert_clip(0, color).unwrap();
                Ok(())
            })
            .unwrap();
        a.place_recording(screen_media, Some(camera_media));
        let timeline = &a.project().timeline;
        let [screen, voice, system, camera] = a.state.selection[..] else {
            panic!(
                "screen, voice, system audio and webcam clips: {:?}",
                a.state.selection
            );
        };
        let placed = |id| (timeline.find(id).unwrap().track, timeline.clip(id).unwrap());
        let (screen_track, screen) = placed(screen);
        let (voice_track, _) = placed(voice);
        let (system_track, _) = placed(system);
        let (camera_track, camera) = placed(camera);
        assert_eq!(screen_track, 0);
        assert_eq!(screen.start, secs(2.0), "after what was there");
        assert_eq!(camera.start, screen.start, "starts with the screen");
        assert!(camera_track > screen_track);
        assert!(camera_track != voice_track && camera_track != system_track);
        assert_eq!(camera.source.media_id(), Some(camera_media));
        assert!(camera.source.has_video() && !camera.source.has_audio());
        assert_eq!(
            camera.transform,
            crate::recording_layout::picture_in_picture([1280, 720], a.canvas_size())
        );
        // One undo step takes all four clips away again.
        a.doc.editor.undo();
        assert_eq!(a.project().timeline.all_clip_ids().len(), 1);
    }

    #[test]
    fn speed_commands_take_the_whole_recording_along() {
        let mut a = EditorApp::new(&Context::default(), settings(), None, None);
        let (screen_media, camera_media) = (MediaId(1), MediaId(2));
        // The webcam file is a frame longer than the screen recording.
        let mut camera_file = webcam(camera_media);
        camera_file.info.duration = secs(3.0) + FrameRate::FPS_30.frame_duration();
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(screen_media));
                p.media.push(camera_file);
                Ok(())
            })
            .unwrap();
        a.place_recording(screen_media, Some(camera_media));
        let [screen, voice, system, camera] = a.state.selection[..] else {
            panic!(
                "screen, voice, system audio and webcam clips: {:?}",
                a.state.selection
            );
        };
        let timeline = &a.project().timeline;
        let link = timeline.clip(screen).unwrap().link;
        assert!(link.is_some(), "the clips of a recording are linked");
        for id in [voice, system, camera] {
            assert_eq!(timeline.clip(id).unwrap().link, link);
        }
        // Faster with only the screen selected keeps the microphone, the system audio
        // and the webcam in sync with it.
        a.state.selection = vec![screen];
        a.execute(&Context::default(), Action::SpeedUp);
        let timeline = &a.project().timeline;
        let screen = timeline.clip(screen).unwrap();
        assert_eq!(screen.speed.factor(), 1.25);
        for id in [voice, system, camera] {
            let clip = timeline.clip(id).unwrap();
            assert_eq!(
                (clip.start, clip.source_in, clip.speed),
                (screen.start, screen.source_in, screen.speed),
                "{id:?}"
            );
        }
    }

    #[test]
    fn holding_a_frame_of_the_whole_recording_inserts_the_time_once() {
        let length = ui::speed::SpeedUiState::default().freeze_length;
        let frame = FrameRate::FPS_30.frame_duration();
        // The webcam file as long as the screen recording, and a frame longer.
        for extra in [Time::ZERO, frame] {
            for action in [Action::HoldLastFrame, Action::HoldFirstFrame] {
                let mut a = EditorApp::new(&Context::default(), settings(), None, None);
                let (screen_media, camera_media) = (MediaId(1), MediaId(2));
                let mut camera_file = webcam(camera_media);
                camera_file.info.duration = secs(3.0) + extra;
                a.doc
                    .editor
                    .apply("Setup", |p| -> Result<(), ()> {
                        p.media.push(recording(screen_media));
                        p.media.push(camera_file);
                        Ok(())
                    })
                    .unwrap();
                a.place_recording(screen_media, Some(camera_media));
                let [screen, voice, system, camera] = a.state.selection[..] else {
                    panic!("four parts: {:?}", a.state.selection);
                };
                let before = a.project().clone();
                let track = |id| before.timeline.find(id).unwrap().track;
                let layout = |a: &EditorApp, id| -> Vec<(Time, Time, bool)> {
                    a.project().timeline.tracks[track(id)]
                        .clips
                        .iter()
                        .map(|c| (c.start, c.end(), c.is_still()))
                        .collect()
                };
                a.execute(&Context::default(), action);
                let case = format!("{action:?}, webcam {extra:?} longer");
                assert_eq!(a.state.selection.len(), 2, "{case}: both stills selected");
                let (screen_end, camera_end) = (secs(3.0), secs(3.0) + extra);
                if action == Action::HoldLastFrame {
                    // The time goes in where the webcam ends: the screen holds until then.
                    assert_eq!(
                        layout(&a, screen),
                        [
                            (Time::ZERO, screen_end, false),
                            (screen_end, camera_end + length, true)
                        ],
                        "{case}"
                    );
                    for id in [voice, system] {
                        assert_eq!(layout(&a, id), [(Time::ZERO, screen_end, false)]);
                    }
                    assert_eq!(
                        layout(&a, camera),
                        [
                            (Time::ZERO, camera_end, false),
                            (camera_end, camera_end + length, true)
                        ],
                        "{case}"
                    );
                } else {
                    assert_eq!(
                        layout(&a, screen),
                        [
                            (Time::ZERO, length, true),
                            (length, length + screen_end, false)
                        ],
                        "{case}"
                    );
                    for id in [voice, system] {
                        assert_eq!(
                            layout(&a, id),
                            [(length, length + screen_end, false)],
                            "{case}: the audio waits"
                        );
                    }
                    assert_eq!(
                        layout(&a, camera),
                        [
                            (Time::ZERO, length, true),
                            (length, length + camera_end, false)
                        ],
                        "{case}"
                    );
                }
                assert_eq!(a.project().timeline.end(), camera_end + length, "{case}");
                // One undo step.
                a.doc.editor.undo();
                assert!(a.project() == &before, "{case}");
            }
        }
    }

    #[test]
    fn holding_a_frame_of_a_copy_keeps_the_recording_under_it_playing() {
        // A copy pasted at 1 s on the tracks above plays the same files over the
        // recording: Hold First Frame of the copied screen pauses the copy, not the
        // recording's sounds.
        let ctx = Context::default();
        let mut a = EditorApp::new(&ctx, settings(), None, None);
        let (screen_media, camera_media) = (MediaId(1), MediaId(2));
        a.doc
            .editor
            .apply("Setup", |p| -> Result<(), ()> {
                p.media.push(recording(screen_media));
                p.media.push(webcam(camera_media));
                Ok(())
            })
            .unwrap();
        a.place_recording(screen_media, Some(camera_media));
        a.state.quick_layout = None;
        let original = a.state.selection.clone();
        a.execute(&ctx, Action::Copy);
        a.state.playhead = secs(1.0);
        a.state.focused_track = 4;
        a.execute(&ctx, Action::Paste);
        let copy = a.state.selection.clone();
        assert_eq!(copy.len(), 4, "{copy:?}");
        let before = a.project().clone();
        a.state.selection = vec![copy[0]];
        a.execute(&ctx, Action::HoldFirstFrame);
        let timeline = &a.project().timeline;
        assert!(timeline.all_clip_ids().len() > before.timeline.all_clip_ids().len());
        for id in &original {
            assert_eq!(timeline.clip(*id), before.timeline.clip(*id), "{id:?}");
        }
        let at = secs(2.5);
        let shown: Vec<Option<Time>> = original
            .iter()
            .map(|id| timeline.clip(*id).map(|clip| clip.source_time(at)))
            .collect();
        assert!(shown.iter().all(|t| *t == Some(at)), "{shown:?}");
        // The copy waits for its held frame, in sync.
        let starts: Vec<Time> = copy
            .iter()
            .map(|id| timeline.clip(*id).unwrap().start)
            .collect();
        assert!(
            starts
                .iter()
                .all(|start| *start == starts[0] && *start > secs(1.0))
        );
    }

    #[test]
    fn edits_and_imports_wait_for_the_end_of_a_timeline_drag() {
        let mut h = harness();
        let id = shape_on_timeline(&mut h);
        let (pps, from) = {
            let timeline = &app(&mut h).state.timeline;
            (
                timeline.pixels_per_second,
                timeline.screen_pos(secs(1.0), 0, 2),
            )
        };
        let half = from + egui::vec2(pps / 2.0, 0.0);
        let to = from + egui::vec2(pps, 0.0);
        press_and_drag(&mut h, from, half);
        assert!(app(&mut h).is_dragging_edit());
        assert!(app(&mut h).project().timeline.clip(id).unwrap().start > Time::ZERO);

        // A probe finishes, the marker shortcut and undo are pressed: nothing changes
        // under the drag.
        app(&mut h).media.push_ready(recording(MediaId(100)));
        h.key_press(Key::M);
        h.step();
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.step();
        let a = app(&mut h);
        assert!(a.project().media.is_empty(), "the import waits");
        assert!(a.project().timeline.markers.is_empty(), "the marker waits");
        assert!(a.project().timeline.clip(id).unwrap().start > Time::ZERO);

        move_pointer(&mut h, half, to);
        release_at(&mut h, to);
        let a = app(&mut h);
        let start = a.project().timeline.clip(id).unwrap().start;
        assert!(
            (start.as_seconds() - 1.0).abs() < 0.05,
            "moved to {start:?}"
        );
        assert_eq!(a.project().media.len(), 1, "imported after the drop");
        assert_eq!(
            a.project().timeline.markers.len(),
            1,
            "marked after the drop"
        );

        // Each is its own undo step after the move; undo during the drag did nothing.
        let undo = |h: &mut TestHarness| {
            app(h).state.run(Action::Undo);
            h.step();
        };
        undo(&mut h);
        assert!(app(&mut h).project().media.is_empty());
        undo(&mut h);
        let a = app(&mut h);
        assert!(a.project().timeline.markers.is_empty());
        assert_eq!(a.project().timeline.clip(id).unwrap().start, start);
        undo(&mut h);
        assert_eq!(
            app(&mut h).project().timeline.clip(id).unwrap().start,
            Time::ZERO
        );
    }

    #[test]
    fn esc_during_a_timeline_drag_keeps_one_move_and_the_selection() {
        // A timeline drag follows the pointer until the button is released (egui
        // itself only aborts widget drags on Esc, such as a canvas move).
        let mut h = harness();
        let id = shape_on_timeline(&mut h);
        let before = app(&mut h).doc.editor.undo_id();
        let (pps, from) = {
            let timeline = &app(&mut h).state.timeline;
            (
                timeline.pixels_per_second,
                timeline.screen_pos(secs(1.0), 0, 2),
            )
        };
        let half = from + egui::vec2(pps / 2.0, 0.0);
        let to = from + egui::vec2(pps, 0.0);
        press_and_drag(&mut h, from, half);
        assert!(app(&mut h).is_dragging_edit());
        h.key_press(Key::Escape);
        h.step();
        let a = app(&mut h);
        assert_eq!(a.state.selection, [id], "Esc waits for the drop");
        assert!(a.is_dragging_edit(), "the drag goes on");
        move_pointer(&mut h, half, to);
        release_at(&mut h, to);
        let a = app(&mut h);
        let start = a.project().timeline.clip(id).unwrap().start;
        assert!(
            (start.as_seconds() - 1.0).abs() < 0.05,
            "moved to {start:?}"
        );
        assert_eq!(a.state.selection, [id]);
        // The whole move is one undo step.
        a.finish_live_edit();
        assert!(a.doc.editor.undo());
        assert_eq!(a.doc.editor.undo_id(), before);
        assert_eq!(a.project().timeline.clip(id).unwrap().start, Time::ZERO);
        // After the drop, Esc deselects as usual.
        h.key_press(Key::Escape);
        h.step();
        assert!(app(&mut h).state.selection.is_empty());
    }

    #[test]
    fn a_canvas_drag_continues_after_an_edit_in_between() {
        let mut h = harness();
        let id = shape_on_timeline(&mut h);
        let position = |a: &EditorApp| {
            a.project()
                .timeline
                .clip(id)
                .unwrap()
                .transform
                .position
                .value
        };
        let placed = position(app(&mut h));
        let (from, scale) = {
            let a = app(&mut h);
            let clip = a.project().timeline.clip(id).unwrap();
            let pl =
                ct_engine::composition::placement(a.project(), clip, 0, a.state.playhead).unwrap();
            let [x, y] = pl.full_transform.apply(0.5, 0.5);
            let view = a.state.canvas.last_view;
            let s = view.width() / a.canvas_size()[0] as f32;
            (egui::pos2(view.left() + x * s, view.top() + y * s), s)
        };
        let half = from + egui::vec2(20.0, 0.0);
        let to = from + egui::vec2(40.0, 0.0);
        press_and_drag(&mut h, from, half);
        assert!(app(&mut h).is_dragging_edit());
        // An edit that does not wait for the drop ends the drag's undo step.
        app(&mut h).edit("Add marker", |p| Ok(p.timeline.add_marker(secs(3.0), "")));
        move_pointer(&mut h, half, to);
        release_at(&mut h, to);
        let moved = position(app(&mut h));
        assert!(
            (moved[0] - (placed[0] + 40.0 / scale)).abs() < 0.5,
            "moved by the pointer's distance: {placed:?} -> {moved:?}"
        );
        assert_eq!(moved[1], placed[1]);
    }

    const FREEZE: ui::visual_fx::FxPayload =
        ui::visual_fx::FxPayload::Effect(ui::visual_fx::FxKind::FreezeRegion);

    #[test]
    fn esc_ends_region_editing_before_it_deselects() {
        let mut h = harness();
        let [screen, ..] = placed_recording(app(&mut h));
        let a = app(&mut h);
        a.state.selection = vec![screen];
        a.state.playhead = secs(1.0);
        ui::visual_fx::apply(a, &[screen], FREEZE);
        a.state.timeline.range = Some((secs(0.5), secs(1.5)));
        h.step();
        assert_eq!(app(&mut h).state.canvas.region_edit, Some(screen));
        h.key_press(Key::Escape);
        h.step();
        let a = app(&mut h);
        assert_eq!(a.state.canvas.region_edit, None, "editing ends");
        assert_eq!(a.state.selection, [screen], "the clip stays selected");
        assert!(a.state.timeline.range.is_some());
        h.key_press(Key::Escape);
        h.step();
        let a = app(&mut h);
        assert!(a.state.selection.is_empty(), "a second Esc deselects");
        assert_eq!(a.state.timeline.range, None);
    }

    #[test]
    fn esc_deselects_at_once_while_the_edited_region_is_off_the_canvas() {
        // In both cases neither the region nor the clip's handles are drawn, so Esc
        // has nothing to end on the canvas. The playhead leaves the clip:
        let playhead_away: fn(&mut TestHarness, ClipId) = |h, clip| {
            let end = app(h).project().timeline.clip(clip).unwrap().end();
            app(h).state.playhead = end + secs(2.0);
            h.step();
        };
        // Or a double click on the clip opens its media in a preview, which stands in
        // for the canvas while the clip stays selected under the playhead:
        let media_preview: fn(&mut TestHarness, ClipId) = |h, clip| {
            let at = {
                let a = app(h);
                let track = a.project().timeline.find(clip).unwrap().track;
                let tracks = a.project().timeline.tracks.len();
                a.state.timeline.screen_pos(secs(1.0), track, tracks)
            };
            double_click_at(h, at);
            let a = app(h);
            assert!(a.preview.is_some(), "the preview replaces the canvas");
            assert_eq!(a.state.selection, [clip]);
            assert!(
                a.project()
                    .timeline
                    .clip(clip)
                    .unwrap()
                    .contains(a.shown_time())
            );
        };
        for (case, hide) in [("playhead away", playhead_away), ("preview", media_preview)] {
            let mut h = harness();
            let a = app(&mut h);
            // A silent screen video: its preview plays no sound.
            let mut video = recording(MediaId(1));
            video.info.audio.clear();
            a.doc
                .editor
                .apply("Setup", |p| -> Result<(), ()> {
                    p.media.push(video);
                    Ok(())
                })
                .unwrap();
            a.media.sync(a.doc.project());
            let clip = media_clip(&mut h, secs(3.0), false);
            let a = app(&mut h);
            a.state.playhead = secs(1.0);
            ui::visual_fx::apply(a, &[clip], FREEZE);
            a.state.timeline.range = Some((secs(0.5), secs(1.5)));
            h.step();
            assert_eq!(app(&mut h).state.canvas.region_edit, Some(clip), "{case}");
            hide(&mut h, clip);
            assert_eq!(app(&mut h).state.canvas.region_edit, Some(clip), "{case}");
            h.key_press(Key::Escape);
            h.step();
            let a = app(&mut h);
            assert!(a.state.selection.is_empty(), "one Esc deselects: {case}");
            assert_eq!(a.state.timeline.range, None, "{case}");
            assert_eq!(a.state.canvas.region_edit, None, "{case}");
        }
    }

    #[test]
    fn a_dragged_freeze_region_marks_only_clips_that_can_take_it() {
        let mut h = harness();
        let [screen, ..] = placed_recording(app(&mut h));
        let a = app(&mut h);
        let track = a.project().timeline.find(screen).unwrap().track;
        let matte = Clip::new(
            secs(4.0),
            secs(2.0),
            ClipSource::Color([40, 120, 220, 255]),
            Time::ZERO,
            None,
        );
        let matte = a
            .edit("Matte", |p| p.timeline.insert_clip(track, matte))
            .unwrap();
        a.state.selection.clear();
        h.step();
        let (on_matte, on_screen) = {
            let a = app(&mut h);
            let tracks = a.project().timeline.tracks.len();
            let timeline = &a.state.timeline;
            (
                timeline.screen_pos(secs(5.0), track, tracks),
                timeline.screen_pos(secs(1.0), track, tracks),
            )
        };
        let hover = |h: &mut TestHarness, at: Pos2| {
            egui::DragAndDrop::set_payload(&h.ctx, FREEZE);
            h.hover_at(at);
            h.step();
            h.output().platform_output.cursor_icon
        };
        assert_eq!(hover(&mut h, on_matte), egui::CursorIcon::NoDrop);
        assert_eq!(hover(&mut h, on_screen), egui::CursorIcon::Copy);

        // Dropped on the matte, it says why nothing happens.
        hover(&mut h, on_matte);
        release_at(&mut h, on_matte);
        let a = app(&mut h);
        assert!(a.project().timeline.clip(matte).unwrap().effects.is_empty());
        assert_eq!(
            a.state.notice.as_ref().map(|n| n.text.clone()),
            Some(ct_i18n::tr("fx-freeze-video-only"))
        );
        assert!(a.state.selection.is_empty());
        // Dropped on the recording's picture, it is added there.
        hover(&mut h, on_screen);
        release_at(&mut h, on_screen);
        let a = app(&mut h);
        assert!(
            a.project()
                .timeline
                .clip(screen)
                .unwrap()
                .effects
                .freeze
                .is_some()
        );
        assert_eq!(a.state.selection, [screen]);
    }
}
