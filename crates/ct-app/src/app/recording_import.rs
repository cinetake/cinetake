//! Adoption is the last step of recording recovery: a durable project before acknowledgement.

use super::{EditorApp, PendingRecording};
use crate::media_library::EntryStatus;
use ct_capture::recovery::{PublishedRecording, Registry};
use egui::Context;
use std::path::Path;

#[cfg(test)]
mod tests;

impl EditorApp {
    pub(super) fn recording_is_placed(&self, path: &Path) -> bool {
        let root = self.doc.root_project();
        let owners: std::collections::HashSet<_> = root
            .media
            .iter()
            .filter(|item| item.path == path)
            .map(|item| item.id)
            .collect();
        !owners.is_empty()
            && root.timeline.clips_recursive().iter().any(|clip| {
                clip.source
                    .media_id()
                    .is_some_and(|id| owners.contains(&id))
            })
    }

    pub(super) fn prepare_recording_sources(
        &mut self,
        screen: &Path,
        webcam: Option<&Path>,
    ) -> (
        Option<ct_model::MediaId>,
        Option<ct_model::MediaId>,
        Vec<ct_model::MediaItem>,
    ) {
        let paths: Vec<_> = std::iter::once(screen)
            .chain(webcam)
            .map(Path::to_owned)
            .collect();
        self.media.sync(self.doc.root_project());
        self.prepare_media_import(&paths);
        let mut staged = Vec::new();
        for item in self
            .pending_recordings
            .iter()
            .flat_map(|pending| &pending.staged)
        {
            if paths.contains(&item.path)
                && !staged
                    .iter()
                    .any(|other: &ct_model::MediaItem| other.id == item.id)
            {
                staged.push(item.clone());
            }
        }
        let owner = |path: &Path| {
            self.doc
                .root_project()
                .media
                .iter()
                .chain(&staged)
                .find(|item| item.path == path)
                .map(|item| item.id)
        };
        (owner(screen), webcam.and_then(owner), staged)
    }

    pub fn recording_recovery_open(&self) -> bool {
        self.recording_recovery
            .as_ref()
            .is_some_and(|state| state.is_open())
    }

    pub fn discover_recordings(&mut self, ctx: &Context) {
        if let Some(state) = &mut self.recording_recovery {
            state.discover(ctx);
        }
    }

    pub fn recording_registry(&self) -> Option<&Registry> {
        self.recording_recovery
            .as_ref()
            .map(|state| state.registry())
    }

    pub(super) fn poll_recording_recovery(&mut self) {
        #[cfg(windows)]
        self.pending_recordings.retain(|pending| {
            if let Some(take) = &pending.take
                && !take.belongs_to_document(&self.doc)
            {
                take.finish_import(false);
                return false;
            }
            true
        });
        if self.pending_recovery_import.is_none()
            && let Some(state) = &mut self.recording_recovery
        {
            self.pending_recovery_import = state.poll();
        }
        if !self.is_dragging_edit()
            && let Some(recording) = self.pending_recovery_import.take()
        {
            self.import_managed_recording(recording);
        }
        // A failed probe must release its lease, leaving it discoverable next time.
        let failed: Vec<_> = self
            .pending_recordings
            .iter()
            .enumerate()
            .filter_map(|(index, pending)| {
                self.media
                    .entries()
                    .iter()
                    .any(|entry| {
                        pending
                            .screen
                            .map_or(entry.path == pending.path, |id| id == entry.id)
                            && matches!(entry.status, EntryStatus::Failed(_))
                    })
                    .then_some(index)
            })
            .collect();
        for index in failed.into_iter().rev() {
            let pending = self.pending_recordings.remove(index);
            #[cfg(windows)]
            if let Some(take) = &pending.take {
                take.finish_import(false);
            }
            drop(pending);
            self.notify(ct_i18n::tr("recording-handoff-not-placed"), true);
        }
    }

    pub(super) fn show_recording_recovery(&mut self, ctx: &Context) {
        let allow = self.state.pending.is_none()
            && !self.can_offer_recovery()
            && !self.state.show_preferences
            && !self.state.show_about
            && !self.state.update_check.open
            && self.state.quick_layout.is_none()
            && self.state.export_dialog.is_none()
            && self.state.export_run.is_none()
            && self.state.batch_export.is_none()
            && !self.state.project_package.is_busy()
            && !self.state.media_replace.is_open()
            && !self.state.image_sequence.is_open()
            && !self.state.project_format.is_open()
            && self.state.track_settings.is_none()
            && !self.state.fullscreen_preview.owns_frame()
            && !self.is_recorder_open()
            && !self.is_dragging_edit();
        if let Some(state) = &mut self.recording_recovery {
            state.show(ctx, allow);
        }
    }

    /// Keeps the registry lease through asynchronous probing and the project checkpoint.
    pub fn import_managed_recording(&mut self, recording: PublishedRecording) {
        self.import_managed_take(
            recording,
            #[cfg(windows)]
            None,
        );
    }

    pub(crate) fn import_managed_take(
        &mut self,
        recording: PublishedRecording,
        #[cfg(windows)] take: Option<crate::automation::recording::Take>,
    ) {
        #[cfg(windows)]
        if let Some(owner) = &take
            && !owner.belongs_to(self)
        {
            owner.finish_import(false);
            return;
        }
        #[cfg(windows)]
        if let Some(owner) = &take
            && crate::scene_package::takes::defer_managed_import(self, &recording, owner)
        {
            return;
        }
        if self
            .pending_recordings
            .iter()
            .any(|pending| pending.path == recording.path)
        {
            #[cfg(windows)]
            if let Some(owner) = take {
                owner.finish_import(false);
            }
            return;
        }
        if self.recording_is_placed(&recording.path) {
            // The project autosave may have survived a crash before registry acknowledgement.
            let checkpointed = self.checkpoint_recording(recording);
            #[cfg(windows)]
            if let Some(owner) = take {
                owner.finish_import(checkpointed);
            }
            #[cfg(not(windows))]
            let _ = checkpointed;
            return;
        }
        let cursor = recording
            .cursor_path
            .clone()
            .unwrap_or_else(|| recording.path.with_extension(ct_brand::CURSOR_EXT));
        let (existing, camera, staged) =
            self.prepare_recording_sources(&recording.path, recording.webcam.as_deref());
        if let (Some(id), Some(path)) = (existing, &recording.cursor_path) {
            self.media.use_recording_cursor(id, path);
        } else if recording.cursor_path.is_some() {
            self.media
                .import_recording(recording.path.clone(), cursor.clone());
        } else {
            self.media.import([recording.path.clone()]);
        }
        if let Some(path) = &recording.webcam {
            self.media.import([path.clone()]);
        }
        #[cfg(windows)]
        let approved = take.is_some();
        #[cfg(not(windows))]
        let approved = false;
        self.pending_recordings.push(PendingRecording {
            path: recording.path.clone(),
            cursor,
            webcam: recording.webcam.clone(),
            screen: existing,
            camera,
            managed: Some(recording),
            #[cfg(windows)]
            take,
            staged,
        });
        self.state.active_tool = crate::ui::tools::Tool::Media;
        if !approved {
            self.settings.show_tools = true;
        }
    }

    pub(super) fn checkpoint_recording(&mut self, recording: PublishedRecording) -> bool {
        let result = self
            .recording_checkpoint_dir
            .clone()
            .ok_or_else(|| std::io::Error::other("project recovery directory is unavailable"))
            .and_then(|directory| {
                self.doc
                    .checkpoint_recovery_in(&directory)
                    .map_err(std::io::Error::other)
            })
            .and_then(|()| recording.acknowledge());
        if let Err(error) = result {
            self.notify(
                ct_i18n::tr!(
                    "recording-handoff-checkpoint-failed",
                    error = error.to_string()
                ),
                true,
            );
            return false;
        }
        let warnings = recording
            .warnings
            .into_iter()
            .map(crate::recording_recovery::warning_text)
            .collect::<Vec<_>>();
        if !warnings.is_empty() {
            self.notify(warnings.join("\n"), true);
        }
        true
    }
}
