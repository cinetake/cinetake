use super::*;
use panel::Action;

pub(super) fn execute(app: &mut EditorApp, ctx: &egui::Context, action: Action) {
    match action {
        Action::CloseWindow => {
            app.takes.open = false;
            app.takes.cancel();
            return;
        }
        Action::Cancel | Action::CloseReview => {
            app.takes.cancel();
            return;
        }
        _ => {}
    }
    if app.takes.is_busy() || !idle(app) {
        return;
    }
    let result = match action {
        Action::CreateSession | Action::OpenSession => {
            let new = matches!(action, Action::CreateSession);
            let plan = if new {
                match crate::scene_package::shotlist::selected_snapshot(app)
                    .map(|s| admission::plan_from_snapshot(&s))
                    .transpose()
                {
                    Ok(Some(p)) => Some(p),
                    Ok(None) => {
                        app.takes.error(ct_i18n::tr("take-session-no-guide"));
                        return;
                    }
                    Err(e) => {
                        app.takes.error(e);
                        return;
                    }
                }
            } else {
                None
            };
            if let Some(path) = choose_folder(app) {
                open_path(app, ctx, path, plan);
            }
            Ok(())
        }
        Action::SelectShot(id) => {
            app.takes.selected_shot = Some(id);
            app.takes.sequence = None;
            Ok(())
        }
        Action::SelectTake(id) => {
            if app
                .takes
                .recovered
                .as_ref()
                .is_some_and(|r| r.take_id() != id)
            {
                app.takes.recovered = None;
            }
            app.takes.selected_take = Some(id);
            app.takes.sequence = None;
            Ok(())
        }
        Action::NewTakeWorkspace { shot_id } => new_workspace(app, &shot_id),
        Action::RecordSetup => {
            recording::open_setup(app, ctx);
            Ok(())
        }
        Action::OpenTake { id } => open_take(app, &id),
        Action::RecoverTake { id } => recover_take(app, ctx, id),
        Action::ConfirmRecovery { id } => confirm_recovery(app, ctx, &id),
        Action::SetKept { id, kept } => with_session(app, |s| {
            if kept {
                s.restore(&id, &AtomicBool::new(false))
            } else {
                s.discard(&id, &AtomicBool::new(false))
            }
        })
        .map(|_| ()),
        Action::SetPreferred { id, preferred } => with_session(app, |s| {
            if preferred {
                s.prefer(&id, &AtomicBool::new(false))
            } else {
                let shot = s
                    .snapshot()
                    .takes
                    .iter()
                    .find(|t| t.id == id)
                    .ok_or_else(|| std::io::Error::other("unknown take"))?
                    .shot_id
                    .clone();
                s.clear_preferred(&shot, &AtomicBool::new(false))
            }
        })
        .map(|_| ()),
        Action::UpdateGuide => update_guide(app),
        Action::RerenderTake { id } => rerender(app, &id),
        Action::Prepare => {
            prepare(app, ctx, false);
            Ok(())
        }
        Action::Review => {
            prepare(app, ctx, true);
            Ok(())
        }
        Action::ChooseDestination => {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Scene package", &["scenepkg"])
                .save_file()
            {
                app.takes.form.destination = Some(path);
                app.takes.form.reviewed = false;
                app.takes.sequence = None;
            }
            Ok(())
        }
        Action::PreviewTake { id } => preview_take(app, ctx, &id),
        Action::Confirm => {
            publish(app, ctx);
            Ok(())
        }
        Action::Cancel | Action::CloseReview | Action::CloseWindow => unreachable!(),
    };
    if let Err(error) = result {
        app.takes.error(error);
    }
    app.takes.sequence = None;
}

pub(super) fn open_path(
    app: &mut EditorApp,
    ctx: &egui::Context,
    path: PathBuf,
    plan: Option<session::Plan>,
) {
    if app.takes.is_busy() || !idle(app) {
        return;
    }
    if app.takes.session.as_ref().is_some_and(|s| s.root() == path) {
        return;
    }
    if app.takes.state().is_some_and(|s| s.pending.is_some()) {
        app.takes
            .error("Resolve the pending publication before replacing this session");
        return;
    }
    app.takes.cancel();
    app.takes.stamp = Some(Stamp::capture(app));
    work::launch(
        app,
        ctx,
        panel::JobStage::Opening,
        work::Work::Open { path, plan },
    );
}
fn with_session<T>(
    app: &mut EditorApp,
    f: impl FnOnce(&mut session::Session) -> std::io::Result<T>,
) -> std::io::Result<T> {
    let session = app
        .takes
        .session
        .as_mut()
        .ok_or_else(|| std::io::Error::other("no open take session"))?;
    f(session)
}
pub(super) fn new_workspace(app: &mut EditorApp, shot_id: &str) -> std::io::Result<()> {
    if app.doc.is_dirty() {
        return Err(std::io::Error::other(
            "Save the current project before opening a new take workspace",
        ));
    }
    let session = app
        .takes
        .session
        .as_mut()
        .ok_or_else(|| std::io::Error::other("no open take session"))?;
    let take = session.reserve(shot_id, None, &AtomicBool::new(false))?;
    let path = session.paths(&take.id)?.project;
    let authority = Workspace::create(
        app,
        &path,
        [take.canvas.width, take.canvas.height],
        ct_model::FrameRate::new(take.canvas.frame_num, take.canvas.frame_den),
        take.canvas.sample_rate,
    )
    .map_err(std::io::Error::other)?;
    app.takes.workspace = Some(Working::new(app, take.id.clone(), authority));
    app.takes.selected_take = Some(take.id);
    app.takes.native = None;
    app.takes.recovered = None;
    app.takes.sequence = None;
    Ok(())
}
fn open_take(app: &mut EditorApp, id: &str) -> std::io::Result<()> {
    let path = app
        .takes
        .session
        .as_ref()
        .ok_or_else(|| std::io::Error::other("no open take session"))?
        .paths(id)?
        .project;
    let authority = Workspace::open(app, &path).map_err(std::io::Error::other)?;
    app.takes.workspace = Some(Working::new(app, id.into(), authority));
    app.takes.native = None;
    app.takes.recovered = None;
    app.takes.selected_take = Some(id.into());
    Ok(())
}
fn update_guide(app: &mut EditorApp) -> std::io::Result<()> {
    let candidate = crate::scene_package::shotlist::selected_snapshot(app)
        .ok_or_else(|| std::io::Error::other("no admitted guide selected"))?;
    let session = app
        .takes
        .session
        .as_mut()
        .ok_or_else(|| std::io::Error::other("no take session"))?;
    let previous = admission::validate_plan(&session.snapshot().plan)?;
    crate::scene_package::shotlist::validate_update(&previous, &candidate)?;
    session.update_plan(
        &admission::plan_from_snapshot(&candidate)?,
        &AtomicBool::new(false),
    )?;
    Ok(())
}
fn rerender(app: &mut EditorApp, id: &str) -> std::io::Result<()> {
    let canvas = app
        .takes
        .session
        .as_ref()
        .ok_or_else(|| std::io::Error::other("no open take session"))?
        .snapshot()
        .plan
        .canvas
        .clone();
    let working = app
        .takes
        .workspace
        .take()
        .ok_or_else(|| std::io::Error::other("open the selected take workspace first"))?;
    let result = (|| {
        if working.take_id != id {
            return Err(std::io::Error::other(
                "open the selected take workspace first",
            ));
        }
        let authority = working
            .authority
            .refresh(app)
            .map_err(std::io::Error::other)?;
        authority
            .apply_canvas(
                app,
                [canvas.width, canvas.height],
                ct_model::FrameRate::new(canvas.frame_num, canvas.frame_den),
                canvas.sample_rate,
            )
            .map_err(std::io::Error::other)?;
        Ok(())
    })();
    app.takes.workspace = Some(working);
    result
}

pub(super) fn prepare(app: &mut EditorApp, ctx: &egui::Context, repackage: bool) {
    if !idle(app) || app.takes.is_busy() {
        return;
    }
    // Repackaging writes new declarations around the batch under review. It reads
    // neither the editor's project nor needs a render context, and the open review
    // itself holds the editor, so a workspace refresh here would always refuse.
    let repackaging = repackage && app.takes.ready.is_some();
    if repackaging && let Err(problem) = jobs::check_declarations(&app.takes.form) {
        app.takes.error(ct_i18n::tr(problem.message_key()));
        return;
    }
    let current = if repackaging {
        None
    } else if let Some(working) = &app.takes.workspace {
        match working.authority.refresh(app).and_then(|w| w.snapshot(app)) {
            Ok(project) => Some(Box::new(jobs::CurrentProject {
                take_id: working.take_id.clone(),
                project,
            })),
            Err(error) => {
                app.takes.error(error);
                return;
            }
        }
    } else {
        None
    };
    let gpu = if !repackaging {
        match app
            .canvas_renderer
            .as_ref()
            .map(|r| Ok(r.gpu_context()))
            .unwrap_or_else(ct_render::headless_device)
        {
            Ok(gpu) => Some(Arc::new(gpu)),
            Err(e) => {
                app.takes.error(e);
                return;
            }
        }
    } else {
        None
    };
    let Some(session) = app.takes.session.take() else {
        return;
    };
    app.takes.snapshot = Some(session.snapshot().clone());
    app.takes.stamp = Some(Stamp::capture(app));
    let language = app.settings.effective_language();
    let task = if repackaging {
        work::Work::Repackage {
            session,
            batch: app.takes.ready.take().expect("checked outgoing batch"),
            form: app.takes.form.clone(),
        }
    } else {
        // A form the shared rules refuse must not lock the user out of the review
        // that is the only place to correct it: package neutral declarations,
        // and completion marks the user's own entries as not yet packaged.
        app.takes.ready = None;
        work::Work::Prepare {
            session,
            current,
            form: jobs::packaging_form(&app.takes.form),
            gpu: gpu.expect("new render context"),
            language,
        }
    };
    work::launch(
        app,
        ctx,
        if repackage {
            panel::JobStage::Verifying
        } else {
            panel::JobStage::Preparing
        },
        task,
    );
}
fn publish(app: &mut EditorApp, ctx: &egui::Context) {
    if !app.takes.form.reviewed
        || app.takes.dirty_declarations
        || jobs::check_declarations(&app.takes.form).is_err()
        || !app.takes.stamp.as_ref().is_some_and(|s| s.current(app))
    {
        return;
    }
    let Some(path) = app.takes.form.destination.clone() else {
        return;
    };
    if app.takes.session.is_none() || app.takes.ready.is_none() {
        return;
    }
    // Both authorities are present before moving either into the owned job.
    let session = app.takes.session.take().expect("checked session");
    let batch = app.takes.ready.take().expect("checked outgoing batch");
    app.takes.snapshot = Some(session.snapshot().clone());
    app.takes.reviewing = false;
    work::launch(
        app,
        ctx,
        panel::JobStage::Publishing,
        work::Work::Publish {
            session,
            batch,
            path,
        },
    );
}
fn preview_take(app: &mut EditorApp, ctx: &egui::Context, id: &str) -> std::io::Result<()> {
    let batch = app
        .takes
        .ready
        .as_ref()
        .ok_or_else(|| std::io::Error::other("prepare the outgoing package first"))?;
    let row = batch
        .rows
        .iter()
        .find(|r| r.take_id == id)
        .ok_or_else(|| std::io::Error::other("outgoing take not found"))?;
    let custody = row.evaluated.artifact.preview_lease()?;
    app.takes.preview = Some(crate::scene_package::preview::Preview::open_retained(
        row.evaluated.artifact.path().to_owned(),
        row.evaluated.info.clone(),
        ctx,
        custody,
    ));
    Ok(())
}

fn recover_take(app: &mut EditorApp, ctx: &egui::Context, id: String) -> std::io::Result<()> {
    if app.doc.is_dirty() || app.takes.native.is_some() {
        return Err(std::io::Error::other(
            "save the current workspace and retire its recording first",
        ));
    }
    let registry = app
        .recording_registry()
        .cloned()
        .ok_or_else(|| std::io::Error::other("recording recovery registry is unavailable"))?;
    let session = app
        .takes
        .session
        .take()
        .ok_or_else(|| std::io::Error::other("no open take session"))?;
    app.takes.recovered = None;
    app.takes.selected_take = Some(id.clone());
    app.takes.snapshot = Some(session.snapshot().clone());
    app.takes.stamp = Some(Stamp::capture(app));
    work::launch(
        app,
        ctx,
        panel::JobStage::Verifying,
        work::Work::Recover {
            session,
            id,
            registry,
        },
    );
    Ok(())
}
pub(super) fn adopt_recovery(
    app: &mut EditorApp,
    recovered: recovery::Recovered,
) -> std::io::Result<()> {
    recovered.validate_names()?;
    let authority =
        Workspace::open(app, recovered.project_path()).map_err(std::io::Error::other)?;
    let id = recovered.take_id().to_owned();
    let recording = recovered.recording();
    app.takes.workspace = Some(Working::new(app, id.clone(), authority));
    app.takes.selected_take = Some(id);
    app.takes.recovered = Some(recovered);
    let show_tools = app.settings.show_tools;
    app.import_managed_recording(recording);
    app.settings.show_tools = show_tools;
    app.takes.status = Some(ct_i18n::tr("take-session-recovery-note"));
    app.takes.sequence = None;
    Ok(())
}
fn confirm_recovery(app: &mut EditorApp, ctx: &egui::Context, id: &str) -> std::io::Result<()> {
    let recovered = app
        .takes
        .recovered
        .as_ref()
        .ok_or_else(|| std::io::Error::other("recover and save this take first"))?;
    let working = app
        .takes
        .workspace
        .as_ref()
        .ok_or_else(|| std::io::Error::other("recovered workspace unavailable"))?;
    if recovered.take_id() != id
        || working.take_id != id
        || app.takes.selected_take.as_deref() != Some(id)
    {
        return Err(std::io::Error::other("recovery selection changed"));
    }
    let authority = working
        .authority
        .refresh(app)
        .map_err(std::io::Error::other)?;
    let checkpoint = recovered.checkpoint(&authority, app)?;
    let session = app
        .takes
        .session
        .take()
        .ok_or_else(|| std::io::Error::other("no open take session"))?;
    let recovered = app.takes.recovered.take().expect("checked recovery");
    app.takes.snapshot = Some(session.snapshot().clone());
    app.takes.stamp = Some(Stamp::capture(app));
    work::launch(
        app,
        ctx,
        panel::JobStage::Verifying,
        work::Work::VerifyRecovery {
            session,
            recovered: Box::new(recovered),
            checkpoint: Box::new(checkpoint),
        },
    );
    Ok(())
}

fn choose_folder(app: &mut EditorApp) -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(path) = app.takes.folder_fixture.take() {
        return Some(path);
    }
    #[cfg(not(test))]
    let _ = app;
    rfd::FileDialog::new().pick_folder()
}
