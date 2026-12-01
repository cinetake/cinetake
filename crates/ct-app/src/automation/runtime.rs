//! UI-thread coordinator. The pipe worker only queues bounded bytes.
use super::{
    input_grants::{Approved, Candidate},
    inputs::{Grant, Pending, Stamp},
    panel,
    protocol::*,
    session::Session,
    transport::{Outgoing, Server},
};
use crate::EditorApp;
use egui::Context;
use std::path::PathBuf;

#[derive(Default)]
pub struct Runtime {
    pub panel: panel::State,
    server: Option<Server>,
    pub(super) session: Option<Session>,
    last_command: Option<String>,
    error: Option<String>,
    closing: bool,
    retained_inputs: Vec<Approved>,
}

pub struct View {
    pub color_effect_input: Option<ColorEffectInputView>,
    pub lut_input: Option<LutInputView>,
    pub enabled: bool,
    pub connected: bool,
    pub retiring: bool,
    pub endpoint: Option<String>,
    pub last_command: Option<String>,
    pub error: Option<String>,
    pub save_destination: Option<String>,
    pub export_destination: Option<String>,
    pub export_profile: Option<ExportGrantProfile>,
    pub last_job: Option<String>,
    pub pending_input: Option<PendingInputView>,
    pub project_input: Option<String>,
    pub media_input: Option<String>,
    #[cfg(windows)]
    pub recording_region: Option<String>,
    #[cfg(windows)]
    pub recording_directory: Option<String>,
    #[cfg(windows)]
    pub recording_approved: bool,
    #[cfg(windows)]
    pub recording_state: Option<RecordingState>,
    #[cfg(windows)]
    pub recording_can_configure: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LutInputState {
    Review,
    Preparing,
    Ready,
    Failed,
}
pub struct LutInputView {
    pub path: String,
    pub state: LutInputState,
    pub error: Option<String>,
    pub grant: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorEffectInputState {
    Preparing,
    Review,
    Ready,
    Failed,
}
pub struct ColorEffectInputView {
    pub path: String,
    pub state: ColorEffectInputState,
    pub name: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    pub error: Option<String>,
    pub grant: Option<u64>,
}

pub struct PendingInputView {
    pub title: String,
    pub paths: Vec<String>,
    pub error: Option<String>,
}

impl Runtime {
    pub fn view(&self) -> View {
        let enabled = self.session.as_ref().is_some_and(|s| !s.is_revoked());
        #[cfg(windows)]
        let recording = self.session.as_ref().map(|s| &s.recording);
        View {
            color_effect_input: self
                .session
                .as_ref()
                .and_then(|session| session.inputs.effect_review.view()),
            lut_input: self
                .session
                .as_ref()
                .and_then(|session| session.inputs.lut.view()),
            enabled,
            connected: enabled && self.server.as_ref().is_some_and(|s| s.connected()),
            retiring: !enabled && (self.server.is_some() || self.is_busy()),
            endpoint: enabled
                .then(|| self.server.as_ref().map(|s| s.credentials().0.to_owned()))
                .flatten(),
            last_command: self.last_command.clone(),
            error: self.error.clone(),
            save_destination: self
                .session
                .as_ref()
                .and_then(|s| s.files.save.as_ref())
                .map(|g| g.display.display().to_string()),
            export_destination: self
                .session
                .as_ref()
                .and_then(|s| s.files.export.as_ref())
                .map(|g| g.display.display().to_string()),
            export_profile: self
                .session
                .as_ref()
                .and_then(|s| s.files.export.as_ref())
                .map(|g| g.export_profile),
            last_job: self
                .session
                .as_ref()
                .and_then(|s| s.inputs.last_job().or_else(|| s.files.last_job())),
            pending_input: self
                .session
                .as_ref()
                .and_then(|s| s.inputs.pending.as_ref())
                .map(|p| PendingInputView {
                    title: p.title.clone(),
                    paths: p.candidate.display(),
                    error: None,
                }),
            project_input: self
                .session
                .as_ref()
                .and_then(|s| s.inputs.project.as_ref())
                .map(|g| g.approved.path.display().to_string()),
            media_input: self
                .session
                .as_ref()
                .and_then(|s| s.inputs.media.as_ref())
                .map(|g| format!("{}", g.approved.media_paths().len())),
            #[cfg(windows)]
            recording_region: recording.and_then(super::recording::Access::region_label),
            #[cfg(windows)]
            recording_directory: recording.and_then(super::recording::Access::directory_label),
            #[cfg(windows)]
            recording_approved: recording
                .and_then(super::recording::Access::grant)
                .is_some(),
            #[cfg(windows)]
            recording_state: recording.and_then(super::recording::Access::state),
            #[cfg(windows)]
            recording_can_configure: enabled && !self.is_busy(),
        }
    }
    pub fn credential_secret(&self) -> Option<&str> {
        self.session.as_ref().filter(|s| !s.is_revoked())?;
        self.server.as_ref().map(|s| s.credentials().1)
    }
    pub fn is_busy(&self) -> bool {
        self.session.as_ref().is_some_and(|s| {
            #[cfg(windows)]
            if s.recording.busy() {
                return true;
            }
            s.files.busy() || s.inputs.busy()
        })
    }
    fn stop(&mut self) {
        if let Some(s) = &mut self.session {
            s.revoke();
        }
        if let Some(s) = &mut self.server {
            s.stop();
        }
        self.panel.reveal_secret = false;
    }
}

pub fn enable(app: &mut EditorApp, ctx: &Context) {
    if app.automation.view().enabled || app.automation.view().retiring {
        return;
    }
    let ctx_t = ctx.clone();
    match Server::start(move || ctx_t.request_repaint()) {
        Ok(server) => {
            // The endpoint suffix is random and not the authentication secret.
            let token = server
                .credentials()
                .0
                .rsplit('\\')
                .next()
                .unwrap_or("local")
                .replace('.', "-");
            match Session::new(app, token) {
                Ok(session) => {
                    app.automation.server = Some(server);
                    app.automation.session = Some(session);
                    app.automation.error = None;
                    app.automation.closing = false;
                    app.automation.last_command = None;
                }
                Err(error) => app.automation.error = Some(error.message),
            }
        }
        Err(_) => app.automation.error = Some(ct_i18n::tr("automation-enable-failed")),
    }
}

pub fn disable(app: &mut EditorApp) {
    let mut runtime = std::mem::take(&mut app.automation);
    runtime.stop();
    if let Some(session) = &mut runtime.session {
        session.revoke_color_effect_review(app);
    }
    app.automation = runtime;
}
pub fn cancel_job(app: &mut EditorApp) {
    if let Some(s) = &mut app.automation.session {
        s.files.cancel();
        s.inputs.cancel();
    }
}

#[cfg(windows)]
fn configure_recording(
    app: &mut EditorApp,
    apply: impl FnOnce(&mut Session, &mut EditorApp) -> Result<(), Failure>,
) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = (|| {
        let session = runtime
            .session
            .as_mut()
            .ok_or_else(|| Failure::new(Code::Revoked, "enable sharing first"))?;
        if !session.observe(app) {
            return Err(Failure::new(Code::Revoked, "the shared editor changed"));
        }
        super::recording::ready(app)?;
        if session.recording.busy() || session.files.busy() || session.inputs.busy() {
            return Err(Failure::new(
                Code::Busy,
                "finish the active automation job first",
            ));
        }
        apply(session, app)
    })();
    runtime.error = result.err().map(|error: Failure| error.message);
    app.automation = runtime;
}

#[cfg(windows)]
pub fn choose_recording_region(app: &mut EditorApp, ctx: &Context) {
    configure_recording(app, |s, app| s.recording.choose_region(app, ctx));
}

#[cfg(windows)]
pub fn choose_recording_directory(app: &mut EditorApp, path: PathBuf) {
    configure_recording(app, |s, app| s.recording.choose_directory(app, path));
}

#[cfg(windows)]
pub fn approve_recording(app: &mut EditorApp) {
    configure_recording(app, |s, app| s.recording.approve(app, s.files.id()?));
}

#[cfg(windows)]
pub fn cancel_recording_approval(app: &mut EditorApp) {
    if let Some(s) = &mut app.automation.session {
        s.recording.clear_approval();
    }
}

#[cfg(windows)]
pub(crate) fn finish_recording_region(
    app: &mut EditorApp,
    selection: Option<ct_capture::region::Selection>,
) {
    let mut runtime = std::mem::take(&mut app.automation);
    if let Some(s) = runtime.session.as_mut().filter(|s| !s.is_revoked()) {
        s.recording.finish_region(app, selection);
    }
    app.automation = runtime;
}

/// Keep the shared session and its retirement running during logic-only frames.
#[cfg(windows)]
pub(crate) fn tick_hidden(app: &mut EditorApp, ctx: &Context) {
    if app.automation.session.is_some()
        && ctx.input(|input| input.viewport().visible() == Some(false))
    {
        tick(app, ctx);
    }
}

fn grant(app: &mut EditorApp, path: PathBuf, save: bool) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(s) => {
            if s.observe(app) {
                s.files.grant(path, save)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|e| e.message);
    app.automation = runtime;
}
pub fn grant_save(app: &mut EditorApp, path: PathBuf) {
    grant(app, path, true);
}
pub fn grant_export(app: &mut EditorApp, path: PathBuf) {
    grant(app, path, false);
}

pub fn grant_html_export(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(s) => {
            if s.observe(app) {
                s.files.grant_html(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|e| e.message);
    app.automation = runtime;
}

/// Approve only one host-selected new PNG destination for the current session.
pub fn grant_frame_png(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(s) => {
            if s.observe(app) {
                s.files.grant_frame_png(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|e| e.message);
    app.automation = runtime;
}

/// Approve only one host-selected exact new WAV destination for this session.
pub fn grant_audio_wav(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(session) => {
            if session.observe(app) {
                session.files.grant_audio_wav(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|error| error.message);
    app.automation = runtime;
}

/// Approve only one host-selected exact new WebM destination for this session.
pub fn grant_software_webm(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(session) => {
            if session.observe(app) {
                session.files.grant_software_webm(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|error| error.message);
    app.automation = runtime;
}

/// Approve only one host-selected exact new GIF destination for this session.
pub fn grant_animated_gif(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(session) => {
            if session.observe(app) {
                session.files.grant_animated_gif(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|error| error.message);
    app.automation = runtime;
}

/// Approve only one host-selected exact new M4A destination for this session.
pub fn grant_audio_m4a(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(session) => {
            if session.observe(app) {
                session.files.grant_audio_m4a(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|error| error.message);
    app.automation = runtime;
}

/// Approve only one host-selected exact new MP3 destination for this session.
pub fn grant_audio_mp3(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(session) => {
            if session.observe(app) {
                session.files.grant_audio_mp3(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|error| error.message);
    app.automation = runtime;
}

pub fn grant_scorm_preview_export(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(s) => {
            if s.observe(app) {
                s.files.grant_scorm_preview(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|e| e.message);
    app.automation = runtime;
}

fn choose(app: &mut EditorApp, candidate: Result<Candidate, std::io::Error>, title: String) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = (|| {
        let s = runtime
            .session
            .as_mut()
            .ok_or_else(|| super::inputs::fail("enable sharing first"))?;
        if !s.observe(app) {
            return Err(super::inputs::fail("session was revoked"));
        }
        let candidate = candidate.map_err(super::inputs::fail)?;
        s.inputs.pending = Some(Pending {
            candidate,
            stamp: Stamp::capture(app),
            title,
        });
        Ok(())
    })();
    runtime.error = result.err().map(|e: Failure| e.message);
    app.automation = runtime;
}
pub fn choose_project(app: &mut EditorApp, path: PathBuf) {
    let candidate = Candidate::project(path);
    choose(app, candidate, ct_i18n::tr("automation-project-input"));
}
pub fn choose_media(app: &mut EditorApp, paths: Vec<PathBuf>) {
    let candidate = Candidate::media(paths);
    choose(app, candidate, ct_i18n::tr("automation-media-input"));
}
/// Explicit UI-only one-file LUT selection; this is never a wire path endpoint.
pub fn choose_lut(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = (|| {
        let session = runtime
            .session
            .as_mut()
            .ok_or_else(|| super::inputs::fail("enable sharing first"))?;
        if !session.observe(app) {
            return Err(super::inputs::fail("session was revoked"));
        }
        session.inputs.lut.cancel();
        super::session::automation_mutation_ready(app)?;
        if session.files.busy() || session.inputs.busy() || app.state.project_format.is_open() {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation first",
            ));
        }
        session.inputs.lut.choose(app, path)
    })();
    runtime.error = result.err().map(|error: Failure| error.message);
    app.automation = runtime;
}
pub fn cancel_lut(app: &mut EditorApp) {
    if let Some(session) = &mut app.automation.session {
        session.inputs.lut.cancel();
    }
}
pub fn approve_lut(app: &mut EditorApp) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = (|| {
        let session = runtime
            .session
            .as_mut()
            .ok_or_else(|| super::inputs::fail("enable sharing first"))?;
        if !session.observe(app) {
            return Err(super::inputs::fail("session was revoked"));
        }
        super::session::automation_mutation_ready(app)?;
        if session.files.busy() || session.inputs.busy() || app.state.project_format.is_open() {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation first",
            ));
        }
        let retained = runtime
            .retained_inputs
            .iter()
            .map(Approved::resource_count)
            .sum::<usize>();
        if retained + session.inputs.approved_resources() + 1 > 256 {
            return Err(Failure::new(
                Code::ResourceLimit,
                "input resource capacity is exhausted",
            ));
        }
        let id = session.files.id()?;
        session.inputs.lut.approve(app, id)
    })();
    runtime.error = result.err().map(|error: Failure| error.message);
    app.automation = runtime;
}
/// Choose authorizes only one bounded pure package parse before final metadata approval.
pub fn choose_color_effect(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = (|| {
        let session = runtime
            .session
            .as_mut()
            .ok_or_else(|| super::inputs::fail("enable sharing first"))?;
        if !session.observe(app) {
            return Err(super::inputs::fail("session was revoked"));
        }
        session.inputs.effect_review.cancel();
        super::session::automation_mutation_ready(app)?;
        if session.files.busy()
            || session.inputs.busy()
            || app.state.project_format.is_open()
            || app.custom_color.is_open()
        {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation or human effect review first",
            ));
        }
        session.inputs.effect_review.choose(app, path)
    })();
    runtime.error = result.err().map(|error: Failure| error.message);
    app.automation = runtime;
}
pub fn cancel_color_effect(app: &mut EditorApp) {
    if let Some(session) = &mut app.automation.session {
        session.inputs.effect_review.cancel();
    }
}
pub fn approve_color_effect(app: &mut EditorApp) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = (|| {
        let session = runtime
            .session
            .as_mut()
            .ok_or_else(|| super::inputs::fail("enable sharing first"))?;
        if !session.observe(app) {
            return Err(super::inputs::fail("session was revoked"));
        }
        super::session::automation_mutation_ready(app)?;
        if session.files.busy()
            || session.inputs.busy()
            || app.state.project_format.is_open()
            || app.custom_color.is_open()
        {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation or human effect review first",
            ));
        }
        let retained = runtime
            .retained_inputs
            .iter()
            .map(Approved::resource_count)
            .sum::<usize>();
        if retained + session.inputs.approved_resources() + 1 > 256 {
            return Err(Failure::new(
                Code::ResourceLimit,
                "input resource capacity is exhausted",
            ));
        }
        let id = session.files.id()?;
        session.inputs.effect_review.approve(app, id)
    })();
    runtime.error = result.err().map(|error: Failure| error.message);
    app.automation = runtime;
}
pub fn cancel_input(app: &mut EditorApp) {
    if let Some(s) = &mut app.automation.session {
        s.inputs.pending = None;
    }
}
pub fn approve_input(app: &mut EditorApp) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = (|| {
        let s = runtime
            .session
            .as_mut()
            .ok_or_else(|| super::inputs::fail("enable sharing first"))?;
        if !s.observe(app) {
            return Err(super::inputs::fail("session was revoked"));
        }
        let pending = s
            .inputs
            .pending
            .take()
            .ok_or_else(|| super::inputs::fail("choose files first"))?;
        if !pending.stamp.matches(app) {
            return Err(Failure::new(
                Code::StaleDocument,
                "document changed during approval",
            ));
        }
        // A conservative application-lifetime resource budget includes replaced grants.
        let retained = runtime
            .retained_inputs
            .iter()
            .map(Approved::resource_count)
            .sum::<usize>();
        let active = s.inputs.approved_resources();
        if retained + active + pending.candidate.resource_count() > 256 || s.inputs.busy() {
            return Err(Failure::new(
                Code::ResourceLimit,
                "input capacity is busy or exhausted; close the app before approving more resources",
            ));
        }
        let approved = pending.candidate.approve().map_err(super::inputs::fail)?;
        let id = s.files.id()?;
        let grant = Grant {
            id,
            approved,
            stamp: pending.stamp,
        };
        let old = if grant.approved.project.is_some() {
            s.inputs.project.replace(grant)
        } else {
            s.inputs.media.replace(grant)
        };
        if let Some(old) = old {
            runtime.retained_inputs.push(old.approved);
        }
        Ok(())
    })();
    runtime.error = result.err().map(|e: Failure| e.message);
    app.automation = runtime;
}

pub fn tick(app: &mut EditorApp, ctx: &Context) {
    let mut runtime = std::mem::take(&mut app.automation);
    if let Some(s) = &mut runtime.session {
        s.files.poll();
        if !runtime.closing
            && (!s.observe(app)
                || runtime
                    .server
                    .as_ref()
                    .is_some_and(|s| s.disconnected() || s.is_finished()))
        {
            runtime.stop();
        }
        if let Some(s) = &mut runtime.session {
            if s.is_revoked() {
                s.revoke_color_effect_review(app);
            }
            #[cfg(windows)]
            if s.is_revoked() {
                s.recording.retire(app, ctx);
            }
            s.inputs.poll(app, ctx);
            runtime.retained_inputs.append(&mut s.inputs.retained);
        }
    }
    if let (Some(server), Some(session)) = (&runtime.server, &mut runtime.session)
        && !session.is_revoked()
        && !runtime.closing
        && let Ok(incoming) = server.incoming().try_recv()
    {
        let reply = match decode_request(&incoming.bytes) {
            Ok(request) => {
                runtime.last_command = Some(
                    match request.command {
                        Command::Capabilities {} => "capabilities",
                        Command::Inspect { .. } => "inspect",
                        Command::InspectCaptions { .. } => "inspect_captions",
                        Command::InspectTracks { .. } => "inspect_tracks",
                        Command::InspectClipMarkers { .. } => "inspect_clip_markers",
                        Command::InspectClipKeys { .. } => "inspect_clip_keys",
                        Command::InspectClipCornerKeys { .. } => "inspect_clip_corner_keys",
                        Command::InspectClipBehaviors { .. } => "inspect_clip_behaviors",
                        Command::InspectClipProgressKeys { .. } => "inspect_clip_progress_keys",
                        Command::InspectClipMotionPoints { .. } => "inspect_clip_motion_points",
                        Command::InspectArtworkShapes { .. } => "inspect_artwork_shapes",
                        Command::InspectSvgGradientStops { .. } => "inspect_svg_gradient_stops",
                        Command::InspectTraining { .. } => "inspect_training",
                        Command::InspectMedia { .. } => "inspect_media",
                        Command::InspectMediaStreams { .. } => "inspect_media_streams",
                        Command::ChooseAudioStream { .. } => "choose_audio_stream",
                        Command::LutFromGrant { .. } => "lut_from_grant",
                        Command::ReviewColorEffectFromGrant { .. } => {
                            "review_color_effect_from_grant"
                        }
                        Command::WatermarkFromMedia { .. } => "watermark_from_media",
                        Command::CursorImageFromMedia { .. } => "cursor_image_from_media",
                        Command::MatteFromMedia { .. } => "matte_from_media",
                        Command::SelectClips { .. } => "select_clips",
                        Command::SelectCaption { .. } => "select_caption",
                        Command::Seek { .. } => "seek",
                        Command::SetRange { .. } => "set_range",
                        Command::ClearRange {} => "clear_range",
                        Command::EditBatch { .. } => "edit_batch",
                        Command::FocusRoot {} => "focus_root",
                        Command::FocusGroup { .. } => "focus_group",
                        Command::Undo {} => "undo",
                        Command::Redo {} => "redo",
                        Command::Grants {} => "grants",
                        Command::SaveAs { .. } => "save_as",
                        Command::ExportStart { .. } => "export_start",
                        Command::JobStatus { .. } => "job_status",
                        Command::JobCancel { .. } => "job_cancel",
                        Command::ProjectOpen { .. } => "project_open",
                        Command::MediaImport { .. } => "media_import",
                        Command::PlaceMedia { .. } => "place_media",
                        Command::PlaceMediaWithAudio { .. } => "place_media_with_audio",
                        Command::PlaceMediaInFocus { .. } => "place_media_in_focus",
                        Command::RecordStart { .. } => "record_start",
                        Command::RecordSetPaused { .. } => "record_set_paused",
                        Command::RecordStop { .. } => "record_stop",
                        Command::RecordStatus { .. } => "record_status",
                    }
                    .into(),
                );
                session.dispatch(app, ctx, request)
            }
            Err(error) => Reply {
                sequence: U64(0),
                result: Err(error),
            },
        };
        let terminal = matches!(reply.result, Ok(Outcome::Opened { .. }));
        runtime.retained_inputs.append(&mut session.inputs.retained);
        if let Ok(bytes) = encode_reply(&reply) {
            let _ = incoming.reply.try_send(Outgoing {
                bytes,
                close: terminal,
            });
        }
        if terminal {
            session.revoke();
            runtime.closing = true;
            runtime.panel.reveal_secret = false;
        }
    }
    if runtime.session.as_ref().is_some_and(|s| s.is_revoked()) {
        if let Some(session) = &mut runtime.session {
            session.revoke_color_effect_review(app);
        }
        if let Some(server) = &mut runtime.server
            && server.is_finished()
        {
            let _ = server.join_finished();
            runtime.server = None;
        }
        if runtime.server.is_none() && !runtime.is_busy() {
            runtime.session = None;
            runtime.closing = false;
        }
    }
    if runtime.server.is_some() || runtime.is_busy() {
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
    app.automation = runtime;
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Approve only one host-selected new FLAC destination for this shared session.
pub fn grant_audio_flac(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(s) => {
            if s.observe(app) {
                s.files.grant_audio_flac(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|e| e.message);
    app.automation = runtime;
}

/// Approve one exact host-selected destination for software HEVC, AV1 or ProRes.
pub fn grant_fixed_video(app: &mut EditorApp, path: PathBuf, profile: ExportGrantProfile) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(session) => {
            if session.observe(app) {
                session.files.grant_fixed_video(path, profile)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|error| error.message);
    app.automation = runtime;
}

/// Approve only one host-selected new software MKV destination for this session.
pub fn grant_software_mkv(app: &mut EditorApp, path: PathBuf) {
    let mut runtime = std::mem::take(&mut app.automation);
    let result = match runtime.session.as_mut() {
        Some(session) => {
            if session.observe(app) {
                session.files.grant_software_mkv(path)
            } else {
                Err(Failure::new(Code::Revoked, "enable sharing first"))
            }
        }
        _ => Err(Failure::new(Code::Revoked, "enable sharing first")),
    };
    runtime.error = result.err().map(|error| error.message);
    app.automation = runtime;
}
