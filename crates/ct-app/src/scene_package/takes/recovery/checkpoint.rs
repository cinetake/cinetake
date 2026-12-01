//! Verify on the worker, then recheck the exact editor token on confirmation.
use super::*;
use ct_model::{ClipSource, Time};

pub(crate) struct Checkpoint {
    workspace: Workspace,
    project: Project,
    take_id: String,
}
pub(crate) struct VerifiedCheckpoint {
    checkpoint: Checkpoint,
    // Keep the verified saved file, managed lease and source pins through the
    // ledger completion. No asynchronous result can authorize a different editor.
    _saved: File,
    _recovered: Recovered,
}
pub(super) fn capture(
    recovered: &Recovered,
    workspace: &Workspace,
    app: &EditorApp,
) -> io::Result<Checkpoint> {
    if workspace.path() != recovered.project_path() || app.doc.is_dirty() {
        return Err(invalid(
            "save the exact recovered take workspace before confirmation",
        ));
    }
    let project = workspace.snapshot(app).map_err(io::Error::other)?;
    recording_reference(&project, &recovered.recording.path)?;
    Ok(Checkpoint {
        workspace: workspace.clone(),
        project,
        take_id: recovered.take_id().into(),
    })
}
impl Checkpoint {
    /// Worker-only. Neither project nor ledger is changed by this verification.
    pub(crate) fn verify(
        self,
        mut recovered: Recovered,
        session: &Session,
        cancel: &AtomicBool,
    ) -> io::Result<VerifiedCheckpoint> {
        check(cancel)?;
        recovered.binding.validate(session)?;
        if self.take_id != recovered.take_id() || self.workspace.path() != recovered.project_path()
        {
            return Err(invalid("checkpoint belongs to another recovered take"));
        }
        recovered.resources.verify(cancel)?;
        let mut saved = files::plain(self.workspace.path())?;
        let bytes = files::bounded(&mut saved, MAX_PROJECT, cancel)?;
        let json = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        let project =
            Project::from_json(json, self.workspace.path().parent()).map_err(io::Error::other)?;
        if project != self.project {
            return Err(invalid(
                "saved take checkpoint differs from the reviewed workspace",
            ));
        }
        recording_reference(&project, &recovered.recording.path)?;
        check(cancel)?;
        Ok(VerifiedCheckpoint {
            checkpoint: self,
            _saved: saved,
            _recovered: recovered,
        })
    }
}
impl VerifiedCheckpoint {
    pub(crate) fn take_id(&self) -> &str {
        &self.checkpoint.take_id
    }
    /// Main-thread confirmation only. The caller obtains this object from the
    /// retired worker, checks its current UI selection, and then calls complete.
    /// This consumes no new number/start timestamp and does not change the project.
    pub(crate) fn complete(
        self,
        session: &mut Session,
        app: &EditorApp,
        cancel: &AtomicBool,
    ) -> io::Result<bool> {
        if !self.checkpoint.workspace.matches(app)
            || app.doc.is_dirty()
            || app.doc.root_project() != &self.checkpoint.project
        {
            return Err(invalid(
                "recovery confirmation is stale or the workspace was replaced",
            ));
        }
        self._recovered.binding.validate(session)?;
        self._recovered.resources.validate_names()?;
        files::same(&self._saved, self.checkpoint.workspace.path())?;
        session.complete(self.take_id(), cancel)
    }
}

/// A bin entry, annotation, zero-length clip or another file cannot prove import.
/// The managed publication supplied the actual video; ordinary editing may have
/// trimmed it or placed it inside a group without changing that attribution.
fn recording_reference(project: &Project, path: &Path) -> io::Result<()> {
    let found = project.media.iter().filter(|m| m.path == path && !m.info.is_still_image
        && m.info.duration > Time::ZERO).any(|media| {
        project.timeline.clips_recursive().into_iter().any(|clip| {
            clip.duration > Time::ZERO && matches!(clip.source, ClipSource::Media { media: id, video_stream: Some(index), .. }
                if id == media.id && media.info.video_stream(index).is_some())
        })
    });
    if !found {
        return Err(invalid(
            "saved workspace has no video clip from this managed recording",
        ));
    }
    Ok(())
}
#[cfg(test)]
pub(super) fn reference_for_test(project: &Project, path: &Path) -> io::Result<()> {
    recording_reference(project, path)
}
