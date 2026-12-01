use super::*;

pub(super) enum Work {
    Remember {
        session: session::Session,
        id: String,
        recording: ct_capture::recovery::PublishedRecording,
    },
    Recover {
        session: session::Session,
        id: String,
        registry: ct_capture::recovery::Registry,
    },
    VerifyRecovery {
        session: session::Session,
        recovered: Box<recovery::Recovered>,
        checkpoint: Box<recovery::Checkpoint>,
    },
    Open {
        path: PathBuf,
        plan: Option<session::Plan>,
    },
    Prepare {
        session: session::Session,
        current: Option<Box<jobs::CurrentProject>>,
        form: panel::ExportForm,
        gpu: Arc<ct_render::GpuContext>,
        language: ct_i18n::Language,
    },
    Repackage {
        session: session::Session,
        batch: Box<jobs::Batch>,
        form: panel::ExportForm,
    },
    Publish {
        session: session::Session,
        batch: Box<jobs::Batch>,
        path: PathBuf,
    },
}
pub(super) struct Completion {
    pub session: Option<session::Session>,
    pub batch: Option<Box<jobs::Batch>>,
    pub opened: bool,
    pub prepared: bool,
    pub published: bool,
    pub error: Option<String>,
    pub recovered: Option<recovery::Recovered>,
    pub verified: Option<recovery::VerifiedCheckpoint>,
    pub remembered: Option<(
        ct_capture::recovery::PublishedRecording,
        recovery::RememberedPublication,
    )>,
    pub remembering: bool,
}
impl Completion {
    fn empty() -> Self {
        Self {
            session: None,
            batch: None,
            opened: false,
            prepared: false,
            published: false,
            error: None,
            recovered: None,
            verified: None,
            remembered: None,
            remembering: false,
        }
    }
}
impl Work {
    fn run(self, cancel: &AtomicBool, progress: Arc<Mutex<Option<panel::Progress>>>) -> Completion {
        let mut out = Completion::empty();
        match self {
            Self::Remember {
                session,
                id,
                recording,
            } => {
                out.remembering = true;
                match recovery::remember_publication(&session, &id, &recording, cancel) {
                    Ok(guard) => out.remembered = Some((recording, guard)),
                    Err(e) => out.error = Some(e.to_string()),
                }
                out.session = Some(session);
            }
            Self::Recover {
                session,
                id,
                registry,
            } => {
                match recovery::recover(&session, &id, &registry, cancel) {
                    Ok(recovered) => out.recovered = Some(recovered),
                    Err(e) => {
                        out.error = Some(format!(
                            "{} ({e})",
                            ct_i18n::tr("take-session-recovery-unavailable")
                        ))
                    }
                }
                out.session = Some(session);
            }
            Self::VerifyRecovery {
                session,
                recovered,
                checkpoint,
            } => {
                match (*checkpoint).verify(*recovered, &session, cancel) {
                    Ok(verified) => out.verified = Some(verified),
                    Err(e) => out.error = Some(e.to_string()),
                }
                out.session = Some(session);
            }
            Self::Open { path, plan } => match jobs::open(path, plan, cancel) {
                Ok(session) => {
                    out.session = Some(session);
                    out.opened = true;
                }
                Err(e) => out.error = Some(e.to_string()),
            },
            Self::Prepare {
                session,
                current,
                form,
                gpu,
                language,
            } => {
                match jobs::prepare(
                    &session,
                    current.map(|value| *value),
                    &form,
                    gpu,
                    language,
                    cancel,
                    |done, total| {
                        *progress.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(panel::Progress { done, total });
                    },
                ) {
                    Ok(batch) => {
                        out.batch = Some(Box::new(batch));
                        out.prepared = true;
                    }
                    Err(e) => out.error = Some(e.to_string()),
                }
                out.session = Some(session);
            }
            Self::Repackage {
                session,
                batch,
                form,
            } => {
                match jobs::repackage(&session, *batch, &form, cancel) {
                    Ok(batch) => {
                        out.batch = Some(Box::new(batch));
                        out.prepared = true;
                    }
                    Err(e) => out.error = Some(e.to_string()),
                }
                out.session = Some(session);
            }
            Self::Publish {
                mut session,
                mut batch,
                path,
            } => {
                let result = jobs::publish(&mut session, &mut batch, path, cancel);
                out.published = result.published;
                out.error = result.message;
                out.session = Some(session);
                out.batch = Some(batch);
            }
        }
        out
    }
    fn unavailable(self, error: String) -> Completion {
        let mut out = Completion::empty();
        out.error = Some(error);
        match self {
            Self::Open { .. } => {}
            Self::Remember { session, .. } => {
                out.session = Some(session);
                out.remembering = true;
            }
            Self::Prepare { session, .. } | Self::Recover { session, .. } => {
                out.session = Some(session)
            }
            Self::VerifyRecovery {
                session, recovered, ..
            } => {
                out.session = Some(session);
                out.recovered = Some(*recovered);
            }
            Self::Repackage { session, batch, .. } | Self::Publish { session, batch, .. } => {
                out.session = Some(session);
                out.batch = Some(batch);
            }
        }
        out
    }
}

pub(super) fn launch(app: &mut EditorApp, ctx: &egui::Context, stage: panel::JobStage, work: Work) {
    if app.takes.is_busy() {
        return;
    }
    app.takes.preview = None;
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = cancel.clone();
    let progress = app.takes.progress.clone();
    *progress.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let pending = Arc::new(Mutex::new(Some(work)));
    let owned = pending.clone();
    let repaint = ctx.clone();
    match std::thread::Builder::new()
        .name("guided-take-job".into())
        .spawn(move || {
            let work = owned
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
                .expect("single owned take work");
            let result = work.run(&signal, progress);
            repaint.request_repaint();
            result
        }) {
        Ok(thread) => {
            app.takes.worker = Some(Worker {
                cancel,
                thread: Some(thread),
                stage,
            })
        }
        Err(error) => {
            let result = pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
                .expect("unlaunched work remains owned")
                .unavailable(error.to_string());
            if stage != panel::JobStage::Opening {
                app.takes.session = result.session;
                app.takes.ready = result.batch;
                app.takes.recovered = result.recovered;
                app.takes.snapshot = None;
            }
            if result.remembering
                && let Some(owner) = app.takes.import_owner.take()
            {
                owner.set(crate::automation::protocol::RecordingState::Recoverable);
            }
            app.takes.error(result.error.expect("spawn error"));
        }
    }
    app.takes.sequence = None;
}
