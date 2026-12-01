use super::*;
use crate::{
    automation::{protocol::RecordingState, recording::Take},
    settings::RecordingDefaults,
};
use std::io;

fn pending(app: &EditorApp) -> io::Result<Option<session::TakeRecord>> {
    let Some(working) = &app.takes.workspace else {
        return Ok(None);
    };
    if !working.owns(app) {
        return Err(io::Error::other("take workspace owner changed"));
    }
    if !app.doc.editor.path().is_empty() || app.has_open_live_edit() || app.is_dragging_edit() {
        return Err(io::Error::other(
            "finish the edit and return to the take root before recording",
        ));
    }
    let state = app
        .takes
        .state()
        .ok_or_else(|| io::Error::other("take session is not available"))?;
    let take = state
        .takes
        .iter()
        .find(|t| t.id == working.take_id)
        .ok_or_else(|| io::Error::other("take reservation missing"))?;
    if take.completed {
        return Ok(None);
    }
    if take.recorded_at.is_some() {
        return Err(io::Error::other(
            "recover the existing take or create a new workspace; its start identity cannot be reused",
        ));
    }
    if app
        .takes
        .session
        .as_ref()
        .is_some_and(|session| recovery::has_start_intent(session, &take.id).unwrap_or(true))
    {
        return Err(io::Error::other(
            "this take reservation already has a start attempt; create a new take workspace",
        ));
    }
    let settings = &app.root_project().settings;
    if settings.canvas != [take.canvas.width, take.canvas.height]
        || settings.frame_rate
            != ct_model::FrameRate::new(take.canvas.frame_num, take.canvas.frame_den)
        || settings.sample_rate != take.canvas.sample_rate
    {
        return Err(io::Error::other(
            "restore the captured guide format before recording this new take",
        ));
    }
    Ok(Some(take.clone()))
}
pub(crate) fn recording_defaults(app: &EditorApp) -> io::Result<Option<RecordingDefaults>> {
    Ok(pending(app)?.map(|take| RecordingDefaults {
        microphone: false,
        system_audio: false,
        keystrokes: false,
        camera: false,
        hardware: false,
        fps: take
            .canvas
            .frame_num
            .div_ceil(take.canvas.frame_den)
            .clamp(1, 120),
        ..Default::default()
    }))
}
pub(crate) fn recording_output(app: &EditorApp) -> io::Result<Option<PathBuf>> {
    let Some(take) = pending(app)? else {
        return Ok(None);
    };
    let session = app
        .takes
        .session
        .as_ref()
        .ok_or_else(|| io::Error::other("take session is busy"))?;
    Ok(Some(crate::ui::recorder::new_recording_path(
        &session.paths(&take.id)?.recordings,
    )))
}
pub(crate) fn recording_take(
    app: &mut EditorApp,
    output: &std::path::Path,
) -> io::Result<Option<Take>> {
    let Some(take) = pending(app)? else {
        return Ok(None);
    };
    let folder = app
        .takes
        .session
        .as_ref()
        .ok_or_else(|| io::Error::other("take session unavailable"))?
        .paths(&take.id)?
        .recordings;
    if output.parent().and_then(|p| p.canonicalize().ok()) != Some(folder.canonicalize()?)
        || output.exists()
    {
        return Err(io::Error::other(
            "guided recording destination changed or already exists",
        ));
    }
    if let Some(owner) = &app.takes.native {
        if owner.belongs_to(app) {
            return Ok(Some(owner.clone()));
        }
        return Err(io::Error::other("the actual take owner was replaced"));
    }
    let session = app.takes.session.as_ref().expect("available take session");
    recovery::bind_start(
        session,
        &take.id,
        output,
        &session.paths(&take.id)?.project,
        &AtomicBool::new(false),
    )?;
    let owner = Take::new_guided(app, folder, app.takes.clock)?;
    app.takes.native = Some(owner.clone());
    Ok(Some(owner))
}
pub(super) fn open_setup(app: &mut EditorApp, _ctx: &egui::Context) {
    let result = (|| {
        let working = app
            .takes
            .workspace
            .as_ref()
            .ok_or_else(|| io::Error::other("create a take workspace first"))?;
        let refreshed = working.authority.refresh(app).map_err(io::Error::other)?;
        recording_defaults(app)?;
        app.takes
            .workspace
            .as_mut()
            .expect("checked workspace")
            .authority = refreshed;
        app.state.run(crate::actions::Action::Record);
        Ok::<_, io::Error>(())
    })();
    if let Err(e) = result {
        app.takes.error(e);
    }
}
pub(crate) fn setup_dialog(
    app: &mut EditorApp,
    defaults: &RecordingDefaults,
) -> crate::ui::recorder::RecorderDialog {
    #[cfg(test)]
    if let Some(fixture) = app.takes.setup_fixture.take() {
        return fixture;
    }
    #[cfg(not(test))]
    let _ = app;
    crate::ui::recorder::RecorderDialog::new_with_defaults(defaults)
}
pub(crate) fn take_starter(app: &mut EditorApp) -> Option<crate::ui::recorder::ApprovedStarter> {
    #[cfg(test)]
    {
        app.takes.starter_fixture.take()
    }
    #[cfg(not(test))]
    {
        let _ = app;
        None
    }
}
pub(super) fn observe(app: &mut EditorApp, ctx: &egui::Context) {
    let owned = app.takes.workspace.as_ref().is_some_and(|w| w.owns(app));
    if !owned && app.takes.workspace.is_some() {
        if let Some(owner) = app.takes.native.clone() {
            crate::ui::recorder::stop_approved(app, ctx, &owner);
        }
        app.takes.workspace = None;
        app.takes.sequence = None;
    }
    let Some(native) = app.takes.native.clone() else {
        return;
    };
    let Some(id) = app.takes.workspace.as_ref().map(|w| w.take_id.clone()) else {
        if matches!(
            native.state(),
            RecordingState::Completed
                | RecordingState::Failed
                | RecordingState::Recoverable
                | RecordingState::Cancelled
        ) {
            app.takes.native = None;
        }
        return;
    };
    let Some(session) = app.takes.session.as_mut() else {
        return;
    };
    if let Some(at) = native.started_at()
        && session
            .snapshot()
            .takes
            .iter()
            .find(|t| t.id == id)
            .is_some_and(|t| t.recorded_at.is_none())
        && let Err(error) = session.mark_started(&id, &at, &AtomicBool::new(false))
    {
        app.takes.error(error);
        crate::ui::recorder::stop_approved(app, ctx, &native);
        return;
    }
    match native.state() {
        RecordingState::Completed if owned && native.belongs_to(app) => {
            // The managed handoff has checkpointed recovery. Publish the same
            // owned editable take project before the session calls it complete.
            let path = app
                .takes
                .workspace
                .as_ref()
                .expect("owned workspace")
                .path
                .clone();
            let result = app
                .takes
                .remembered
                .as_ref()
                .ok_or_else(|| io::Error::other("managed take custody was not retained"))
                .and_then(|(_, guard)| guard.validate_names())
                .and_then(|()| app.doc.save_as(&path).map_err(io::Error::other))
                .and_then(|()| {
                    app.takes
                        .session
                        .as_mut()
                        .expect("retained session")
                        .complete(&id, &AtomicBool::new(false))
                });
            if let Err(error) = result {
                app.takes.error(error);
            } else {
                app.takes.status = Some(ct_i18n::tr("take-session-kept"));
            }
            app.takes.native = None;
            app.takes.remembered = None;
            app.takes.sequence = None;
        }
        RecordingState::Failed | RecordingState::Recoverable | RecordingState::Cancelled => {
            app.takes.native = None;
            app.takes.remembered = None;
            app.takes.sequence = None;
        }
        _ => {}
    }
}

/// Intercept only this exact local guided owner. Heavy receipt hashing remains
/// on its owned worker; normal import/ack starts only after successful retirement.
pub(crate) fn defer_managed_import(
    app: &mut EditorApp,
    recording: &ct_capture::recovery::PublishedRecording,
    owner: &Take,
) -> bool {
    if !owner.is_guided() {
        return false;
    }
    let result = (|| -> io::Result<bool> {
        if !owner.belongs_to(app) || !app.takes.native.as_ref().is_some_and(|n| n.same(owner)) {
            return Err(io::Error::other("guided import owner changed"));
        }
        if let Some((path, guard)) = &app.takes.remembered {
            if path != &recording.path {
                return Err(io::Error::other("guided publication changed"));
            }
            guard.validate_names()?;
            return Ok(false);
        }
        if app.takes.is_busy() {
            return Err(io::Error::other("a take job is still retiring"));
        }
        let working = app
            .takes
            .workspace
            .as_ref()
            .filter(|w| w.owns(app))
            .ok_or_else(|| io::Error::other("guided workspace changed"))?;
        let id = working.take_id.clone();
        let at = owner
            .started_at()
            .ok_or_else(|| io::Error::other("guided capture start was not observed"))?;
        let session = app
            .takes
            .session
            .as_mut()
            .ok_or_else(|| io::Error::other("take session unavailable"))?;
        session.mark_started(&id, &at, &AtomicBool::new(false))?;
        let ctx = app
            .takes
            .context
            .clone()
            .ok_or_else(|| io::Error::other("take UI context unavailable"))?;
        let session = app.takes.session.take().expect("retained session");
        app.takes.snapshot = Some(session.snapshot().clone());
        app.takes.import_owner = Some(owner.clone());
        app.takes.stamp = Some(Stamp::capture(app));
        work::launch(
            app,
            &ctx,
            panel::JobStage::Verifying,
            work::Work::Remember {
                session,
                id,
                recording: recording.clone(),
            },
        );
        Ok(true)
    })();
    match result {
        Ok(deferred) => deferred,
        Err(e) => {
            owner.set(RecordingState::Recoverable);
            app.takes.error(e);
            true
        }
    }
}
