//! Exact UI-granted new destinations. Wire clients never supply filesystem paths.
use super::{input_grants::ordinary_spelling, protocol::*, session::automation_mutation_ready};
use crate::{
    EditorApp,
    export_delivery::{self, Delivery},
    export_presets::{ExportOptions, validate_destination},
    ui::export_dialog::ExportRun,
};
use egui::Context;
use std::{fs, io, path::PathBuf};

mod animated_gif;
mod audio_flac;
mod audio_wav;
mod compressed_audio;
pub(super) mod fixed_video;
mod frame_png;
mod html;
mod scorm_preview;
mod software_mkv;
mod software_webm;
mod video_clock;

pub(super) struct Destination {
    pub id: u64,
    pub path: PathBuf,
    pub display: PathBuf,
    pub(super) export_profile: ExportGrantProfile,
    parent: same_file::Handle,
    // Hold canonical ancestors without DELETE sharing on Windows. This is not an
    // OS sandbox against the current user; it pins the approved path during use.
    _pins: Vec<fs::File>,
}

#[cfg(test)]
mod tests;

impl Destination {
    fn new(id: u64, path: PathBuf, extension: &str) -> io::Result<Self> {
        let display = path.clone();
        if !path.is_absolute()
            || path
                .extension()
                .and_then(|s| s.to_str())
                .is_none_or(|s| !s.eq_ignore_ascii_case(extension))
        {
            return Err(io::Error::other(
                "choose a new destination with the required extension",
            ));
        }
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::other("missing file name"))?;
        if name.to_string_lossy().contains(':') {
            return Err(io::Error::other(
                "alternate data streams are not destinations",
            ));
        }
        let parent_path = fs::canonicalize(
            path.parent()
                .ok_or_else(|| io::Error::other("missing parent"))?,
        )?;
        let path = parent_path.join(name);
        let mut pins = Vec::new();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            for ancestor in parent_path.ancestors() {
                pins.push(
                    fs::OpenOptions::new()
                        .read(true)
                        .share_mode(3)
                        .custom_flags(0x02000000)
                        .open(ancestor)?,
                );
            }
        }
        #[cfg(not(windows))]
        pins.push(fs::File::open(&parent_path)?);
        let grant = Self {
            id,
            path,
            display,
            export_profile: ExportGrantProfile::SoftwareMp4,
            parent: same_file::Handle::from_path(parent_path)?,
            _pins: pins,
        };
        grant.validate()?;
        Ok(grant)
    }

    /// A retired job no longer writes here. Drop the no-delete ancestor pins so
    /// the user can rename, move or delete the output folders again.
    fn release_pins(&mut self) {
        self._pins.clear();
    }

    fn validate(&self) -> io::Result<()> {
        if same_file::Handle::from_path(self.path.parent().expect("granted parent"))? != self.parent
        {
            return Err(io::Error::other("destination parent changed"));
        }
        match fs::symlink_metadata(&self.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "destination already exists; choose a new file",
            )),
        }
    }
}

struct Job {
    id: u64,
    run: ExportRun,
    _destination: Destination,
    cancelled: bool,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.run.join_owned();
    }
}

#[derive(Default)]
pub(super) struct Services {
    next_id: u64,
    pub save: Option<Destination>,
    pub export: Option<Destination>,
    job: Option<Job>,
    marking_notice: Option<String>,
}

fn fail(e: impl std::fmt::Display) -> Failure {
    Failure::new(Code::InvalidRequest, &e.to_string())
}

impl Services {
    pub(super) fn id(&mut self) -> Result<u64, Failure> {
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| Failure::new(Code::ResourceLimit, "session IDs exhausted"))?;
        Ok(self.next_id)
    }
    pub fn grant(&mut self, path: PathBuf, save: bool) -> Result<(), Failure> {
        let id = self.id()?;
        let grant =
            Destination::new(id, path, if save { "ctproj" } else { "mp4" }).map_err(fail)?;
        if save {
            self.save = Some(grant);
        } else {
            self.export = Some(grant);
        }
        Ok(())
    }
    pub fn grant_html(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut grant = Destination::new(id, path, "zip").map_err(fail)?;
        grant.export_profile = ExportGrantProfile::OfflineHtml;
        // Keep an earlier unused destination unless the complete new grant passed.
        self.export = Some(grant);
        Ok(())
    }
    pub fn grant_scorm_preview(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut grant = Destination::new(id, path, "zip").map_err(fail)?;
        grant.export_profile = ExportGrantProfile::Scorm12Preview;
        // Do not retire the previous unused grant until validation succeeds.
        self.export = Some(grant);
        Ok(())
    }
    pub fn grant_audio_flac(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut d = Destination::new(id, path, "flac").map_err(fail)?;
        d.export_profile = ExportGrantProfile::AudioFlac;
        self.export = Some(d);
        Ok(())
    }
    pub fn grant_software_webm(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut grant = Destination::new(id, path, "webm").map_err(fail)?;
        grant.export_profile = ExportGrantProfile::SoftwareWebm;
        self.export = Some(grant);
        Ok(())
    }
    pub fn grant_animated_gif(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut grant = Destination::new(id, path, "gif").map_err(fail)?;
        grant.export_profile = ExportGrantProfile::AnimatedGif;
        self.export = Some(grant);
        Ok(())
    }
    pub fn grant_software_mkv(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut grant = Destination::new(id, path, "mkv").map_err(fail)?;
        grant.export_profile = ExportGrantProfile::SoftwareMkv;
        self.export = Some(grant);
        Ok(())
    }
    pub fn grant_fixed_video(
        &mut self,
        path: PathBuf,
        profile: ExportGrantProfile,
    ) -> Result<(), Failure> {
        let format = fixed_video::format(profile)?;
        let id = self.id()?;
        let mut grant = Destination::new(id, path, format.extension()).map_err(fail)?;
        grant.export_profile = profile;
        self.export = Some(grant);
        Ok(())
    }
    pub fn grant_frame_png(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut grant = Destination::new(id, path, "png").map_err(fail)?;
        grant.export_profile = ExportGrantProfile::FramePng;
        // Replace only after the complete new pinned destination passed.
        self.export = Some(grant);
        Ok(())
    }
    pub fn grant_audio_wav(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut grant = Destination::new(id, path, "wav").map_err(fail)?;
        grant.export_profile = ExportGrantProfile::AudioWav;
        self.export = Some(grant);
        Ok(())
    }
    pub fn grant_audio_m4a(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut grant = Destination::new(id, path, "m4a").map_err(fail)?;
        grant.export_profile = ExportGrantProfile::AudioM4a;
        self.export = Some(grant);
        Ok(())
    }
    pub fn grant_audio_mp3(&mut self, path: PathBuf) -> Result<(), Failure> {
        let id = self.id()?;
        let mut grant = Destination::new(id, path, "mp3").map_err(fail)?;
        grant.export_profile = ExportGrantProfile::AudioMp3;
        self.export = Some(grant);
        Ok(())
    }
    pub fn grants(&self) -> Outcome {
        Outcome::Grants {
            save: self.save.as_ref().map(|g| U64(g.id)),
            export: self.export.as_ref().map(|g| U64(g.id)),
            export_profile: self.export.as_ref().map(|g| g.export_profile),
            project: None,
            media: None,
            recording: None,
            lut: None,
            color_effect: None,
        }
    }
    pub fn poll(&mut self) {
        if let Some(job) = &mut self.job {
            job.run.poll();
            // The job stays retained for status, but its worker has returned.
            if job.run.is_finished() {
                job._destination.release_pins();
            }
        }
    }
    pub fn busy(&self) -> bool {
        self.job.as_ref().is_some_and(|j| !j.run.is_finished())
    }
    pub fn cancel(&mut self) {
        if let Some(job) = &mut self.job
            && !job.run.is_finished()
        {
            job.cancelled = true;
            job.run.cancel();
        }
    }
    pub fn revoke(&mut self) {
        self.cancel();
        self.save = None;
        self.export = None;
    }
    pub fn last_job(&self) -> Option<String> {
        self.job.as_ref().map(|j| {
            let key = match self.job_state(j) {
                "running" => "export-running",
                "completed" => "export-done",
                "failed" => "export-failed",
                "cancelling" => "automation-retiring",
                _ => "batch-cancelled",
            };
            let status = format!("{}: {}", j.id, ct_i18n::tr(key));
            match &self.marking_notice {
                Some(notice) => format!("{status}\n{notice}"),
                None => status,
            }
        })
    }
    fn job_state(&self, j: &Job) -> &'static str {
        if !j.run.is_finished() {
            if j.cancelled { "cancelling" } else { "running" }
        } else if matches!(j.run.result(), Some(Ok(()))) {
            "completed"
        } else if j.cancelled {
            "cancelled"
        } else {
            "failed"
        }
    }
    fn status(&self, id: u64) -> Result<Outcome, Failure> {
        let j = self
            .job
            .as_ref()
            .filter(|j| j.id == id)
            .ok_or_else(|| Failure::new(Code::NotFound, "job no longer retained"))?;
        // PNG has one frame even before the worker publishes its first update.
        let progress = j.run.frame_progress().or_else(|| {
            (j._destination.export_profile == ExportGrantProfile::FramePng).then_some((0, 1))
        });
        // Do not disclose native error messages containing ungranted source paths.
        Ok(Outcome::Job {
            job: U64(id),
            state: self.job_state(j).into(),
            error: matches!(j.run.result(), Some(Err(_))).then(|| "export did not complete".into()),
            completed_frames: progress.map(|p| U64(p.0)),
            total_frames: progress.map(|p| U64(p.1)),
        })
    }
    pub fn execute(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        command: &Command,
    ) -> Result<Option<Outcome>, Failure> {
        self.poll();
        match command {
            Command::JobStatus { job } => return self.status(job.0).map(Some),
            Command::JobCancel { job } => {
                self.status(job.0)?;
                self.cancel();
                return self.status(job.0).map(Some);
            }
            _ => {}
        }
        automation_mutation_ready(app)?;
        if ctx.egui_wants_keyboard_input() || self.busy() {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation first",
            ));
        }
        match command {
            Command::SaveAs { grant } => {
                let g = self
                    .save
                    .as_ref()
                    .filter(|g| g.id == grant.0)
                    .ok_or_else(|| {
                        Failure::new(Code::NotFound, "save grant is absent or expired")
                    })?;
                g.validate().map_err(fail)?;
                // The document keeps the ordinary spelling of the pinned canonical
                // parent, so resources stay relative and the title matches UI saves.
                let path = ordinary_spelling(&g.path);
                validate_destination(app.root_project(), app.doc.path.as_deref(), &path)
                    .map_err(|_| fail("destination conflicts with a project resource"))?;
                app.doc
                    .save_as_new(&path)
                    .map_err(|_| fail("new-file save failed; document was not marked saved"))?;
                self.save = None;
                Ok(None)
            }
            Command::ExportStart { grant } => {
                let g = self
                    .export
                    .as_ref()
                    .filter(|g| g.id == grant.0)
                    .ok_or_else(|| {
                        Failure::new(Code::NotFound, "export grant is absent or expired")
                    })?;
                g.validate().map_err(fail)?;
                validate_destination(app.root_project(), app.doc.path.as_deref(), &g.path)
                    .map_err(|_| fail("destination conflicts with a project resource"))?;
                // Arbitrate view ownership before reading the current PNG tick.
                let frame_time = if g.export_profile == ExportGrantProfile::FramePng {
                    Some(frame_png::admit(app)?)
                } else {
                    None
                };
                let project = app.root_project().clone();
                let prepared = match g.export_profile {
                    ExportGrantProfile::AudioWav => audio_wav::build(&project, g.path.clone())?,
                    ExportGrantProfile::AudioM4a | ExportGrantProfile::AudioMp3 => {
                        compressed_audio::build(&project, g.path.clone(), g.export_profile)?
                    }
                    ExportGrantProfile::FramePng => {
                        let path = g.path.clone();
                        let time = frame_time.expect("admitted frame profile");
                        let id = self.id()?;
                        let reasons = crate::export_marking::of_picture(&project, time);
                        let run = frame_png::launch(ctx, path, project, app.doc.path.clone(), time)
                            .map_err(|_| fail("could not start frame export worker"))?;
                        self.marking_notice = reasons.map(|reasons| {
                            ct_i18n::tr!("export-frame-unmarked", reasons = reasons)
                        });
                        if let Some(notice) = &self.marking_notice {
                            app.notify(notice.clone(), true);
                        }
                        self.job = Some(Job {
                            id,
                            run,
                            _destination: self.export.take().expect("validated grant"),
                            cancelled: false,
                        });
                        return self.status(id).map(Some);
                    }
                    ExportGrantProfile::AudioFlac => audio_flac::build(&project, g.path.clone())?,
                    ExportGrantProfile::AnimatedGif => {
                        animated_gif::build(&project, g.path.clone())?
                    }
                    ExportGrantProfile::SoftwareWebm => {
                        software_webm::build(&project, g.path.clone())?
                    }
                    ExportGrantProfile::SoftwareMkv => {
                        software_mkv::build(&project, g.path.clone())?
                    }
                    ExportGrantProfile::SoftwareHevc
                    | ExportGrantProfile::SoftwareAv1
                    | ExportGrantProfile::SoftwareProres => {
                        fixed_video::build(&project, g.path.clone(), g.export_profile)?
                    }
                    ExportGrantProfile::SoftwareMp4 => {
                        let end = video_clock::positive_root_end(&project)?;
                        let options = ExportOptions {
                            hardware: false,
                            range: Some((ct_model::Time::ZERO, end)),
                            ..Default::default()
                        };
                        let prepared = export_delivery::build(
                            &project,
                            &options,
                            Delivery::File,
                            g.path.clone(),
                            &app.doc.name(),
                            ct_i18n::language(),
                        )
                        .map_err(|_| {
                            fail("project cannot be exported with the granted MP4 preset")
                        })?;
                        video_clock::check(prepared.render_job())?;
                        prepared
                    }
                    ExportGrantProfile::OfflineHtml | ExportGrantProfile::Scorm12Preview => {
                        video_clock::positive_root_end(&project)?;
                        let prepared = if g.export_profile == ExportGrantProfile::OfflineHtml {
                            html::build(
                                &project,
                                g.path.clone(),
                                &app.doc.name(),
                                ct_i18n::language(),
                            )
                            .map_err(|_| {
                                fail("project cannot be exported with the granted HTML preset")
                            })?
                        } else {
                            scorm_preview::build(&project, g.path.clone(), &app.doc.name(), ct_i18n::language())
                                .map_err(|_| fail("project cannot be exported with the granted SCORM Preview preset"))?
                        };
                        video_clock::check(prepared.render_job())?;
                        prepared
                    }
                };
                let path = g.path.clone();
                let id = self.id()?;
                let outlook = crate::export_marking::Outlook::of(&project, prepared.render_job());
                // Automation exports have no masks: clips that remove their
                // background refuse the export rather than showing it.
                let run = ExportRun::launch_project(ctx, path, project, prepared, Vec::new())
                    .map_err(|_| fail("could not start export worker"))?;
                let said = outlook.said();
                self.marking_notice = (!said.is_empty()).then(|| {
                    said.iter()
                        .map(|s| outlook.words(*s))
                        .collect::<Vec<_>>()
                        .join("\n")
                });
                if let Some(notice) = &self.marking_notice {
                    app.notify(notice.clone(), said.iter().any(|s| s.is_warning()));
                }
                self.job = Some(Job {
                    id,
                    run,
                    _destination: self.export.take().expect("validated grant"),
                    cancelled: false,
                });
                self.status(id).map(Some)
            }
            _ => Err(Failure::new(Code::InvalidRequest, "not a file command")),
        }
    }
}
