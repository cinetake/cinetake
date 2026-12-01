//! Real owned pipe -> UI-thread dispatch, with generated projects only.
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ct_model::{Clip, ClipId, ClipSource, Project, Time, Timeline};
use egui::Context;

use super::{protocol::*, transport::Client};
use crate::{
    EditorApp, document::Document, settings::Settings, test_failure_artifacts::FailureArtifacts,
};

type WireResult = Result<Reply, String>;

struct Wire {
    requests: Option<mpsc::SyncSender<Request>>,
    replies: mpsc::Receiver<WireResult>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

pub(crate) struct Fixture {
    pub(crate) ctx: Context,
    pub(crate) app: EditorApp,
    pub(crate) clip: ClipId,
    directory: Option<FailureArtifacts>,
    wire: Option<Wire>,
    external_worker: Option<JoinHandle<()>>,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        let directory = FailureArtifacts::new("ct-g8-pipe-app-");
        let ctx = Context::default();
        let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
        let mut project = Project::default();
        project.timeline = Timeline::with_tracks(1);
        let clip = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([20, 40, 60, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        app.doc = Document::new(project, None);
        super::enable(&mut app, &ctx);
        assert!(app.automation.view().enabled);
        assert!(!app.automation.view().connected);
        Self {
            ctx,
            app,
            clip,
            directory: Some(directory),
            wire: None,
            external_worker: None,
        }
    }

    pub(crate) fn credentials(&self) -> (String, String) {
        (
            self.app.automation.view().endpoint.unwrap(),
            self.app.automation.credential_secret().unwrap().to_owned(),
        )
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.directory.as_ref().unwrap().path().join(name)
    }

    pub(crate) fn own_worker(&mut self, worker: JoinHandle<()>) {
        assert!(self.external_worker.is_none());
        self.external_worker = Some(worker);
    }

    pub(crate) fn join_worker(&mut self) {
        let began = Instant::now();
        while self
            .external_worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            super::tick(&mut self.app, &self.ctx);
            assert!(
                began.elapsed() < Duration::from_secs(5),
                "MCP worker must retire"
            );
            thread::sleep(Duration::from_millis(2));
        }
        self.external_worker.take().unwrap().join().unwrap();
    }

    /// Test thread is the only owner of EditorApp; every dispatch happens here.
    pub(crate) fn pump<T>(&mut self, mut ready: impl FnMut() -> Option<T>) -> T {
        let began = Instant::now();
        loop {
            super::tick(&mut self.app, &self.ctx);
            if let Some(value) = ready() {
                return value;
            }
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "owned pipe/app wait exceeded"
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn connect(&mut self) {
        let (pipe, token) = self.credentials();
        let (requests, input) = mpsc::sync_channel::<Request>(1);
        let (answers, replies) = mpsc::channel();
        let (connected, connection) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&stop);
        let worker = thread::spawn(move || {
            let mut client = match Client::connect(&pipe, &token) {
                Ok(client) => client,
                Err(_) => {
                    let _ = connected.send(false);
                    return;
                }
            };
            if connected.send(true).is_err() {
                return;
            }
            while !cancelled.load(Ordering::Acquire) {
                let request = match input.recv_timeout(Duration::from_millis(10)) {
                    Ok(request) => request,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                };
                let bytes = serde_json::to_vec(&request).unwrap();
                let reply = client
                    .exchange(&bytes)
                    .map_err(|_| "owned client exchange failed".to_owned())
                    .and_then(|bytes| {
                        serde_json::from_slice(&bytes).map_err(|_| "invalid typed reply".to_owned())
                    });
                let failed = reply.is_err();
                if answers.send(reply).is_err() || failed {
                    break;
                }
            }
        });
        self.wire = Some(Wire {
            requests: Some(requests),
            replies,
            stop,
            worker: Some(worker),
        });
        assert!(
            self.pump(|| connection.try_recv().ok()),
            "owned client must authenticate"
        );
        assert!(self.app.automation.view().connected);
    }

    fn submit(&self, request: Request) {
        self.wire
            .as_ref()
            .unwrap()
            .requests
            .as_ref()
            .unwrap()
            .send(request)
            .unwrap();
    }

    fn response(&mut self) -> WireResult {
        let began = Instant::now();
        loop {
            super::tick(&mut self.app, &self.ctx);
            match self.wire.as_ref().unwrap().replies.try_recv() {
                Ok(reply) => return reply,
                Err(mpsc::TryRecvError::Disconnected) => return Err("owned client retired".into()),
                Err(mpsc::TryRecvError::Empty) => {}
            }
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "owned command wait exceeded"
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn rpc(&mut self, request: Request) -> Reply {
        self.submit(request);
        self.response().expect("owned live connection")
    }

    fn retire(&mut self) -> bool {
        super::disable(&mut self.app);
        if let Some(wire) = &mut self.wire {
            wire.stop.store(true, Ordering::Release);
            wire.requests = None;
        }
        let began = Instant::now();
        loop {
            super::tick(&mut self.app, &self.ctx);
            let worker_done = self
                .wire
                .as_ref()
                .is_none_or(|wire| wire.worker.as_ref().is_none_or(JoinHandle::is_finished));
            let external_done = self
                .external_worker
                .as_ref()
                .is_none_or(JoinHandle::is_finished);
            if worker_done && external_done && !self.app.automation.view().retiring {
                let mut joined = true;
                if let Some(wire) = &mut self.wire
                    && let Some(worker) = wire.worker.take()
                {
                    joined &= worker.join().is_ok();
                }
                if let Some(worker) = self.external_worker.take() {
                    joined &= worker.join().is_ok();
                }
                return joined;
            }
            if began.elapsed() >= Duration::from_secs(5) {
                return false;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Approved resource handles deliberately outlive Disable and document
    /// replacement. Retain only this owned generated input directory until exit.
    pub(crate) fn close_retaining_inputs(mut self) {
        assert!(
            self.retire(),
            "owned client and server must retire before retaining fixture inputs"
        );
        std::mem::forget(self.directory.take().unwrap());
    }

    pub(crate) fn close(mut self) {
        assert!(
            self.retire(),
            "owned client and server must retire before fixture cleanup"
        );
        let directory = self.directory.take().unwrap();
        drop(self);
        directory.close().unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !self.retire() {
            // Do not replace an original test panic with a cleanup panic.
            eprintln!("owned G8 test cleanup did not complete inside its observation window");
        }
    }
}

fn request(sequence: u64, document: Option<DocumentRef>, command: Command) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document,
        command,
    }
}

fn inspect(fixture: &mut Fixture, sequence: u64) -> Inspection {
    match fixture
        .rpc(request(
            sequence,
            None,
            Command::Inspect {
                clip_offset: U64(0),
                marker_offset: U64(0),
                limit: 64,
            },
        ))
        .result
        .unwrap()
    {
        Outcome::Inspection(value) => value,
        other => panic!("expected inspection, got {other:?}"),
    }
}

fn document(reply: &Reply) -> DocumentRef {
    match reply.result.as_ref().unwrap() {
        Outcome::Edited { document, .. }
        | Outcome::History { document, .. }
        | Outcome::Saved { document } => document.clone(),
        other => panic!("expected document result, got {other:?}"),
    }
}

#[test]
fn actual_pipe_atomic_retry_history_and_granted_save_refuse_late_clobber() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.connect();
    let original = fixture.app.root_project().clone();
    let original_history = fixture.app.doc.editor.undo_id();
    let info = inspect(&mut fixture, 1);
    assert_eq!(info.clip_count, U64(1));
    assert_eq!(info.marker_count, U64(0));
    assert_eq!(info.clips[0].id, U64(fixture.clip.0));
    let edit = request(
        2,
        Some(info.document),
        Command::EditBatch {
            operations: vec![
                Edit::RenameClip {
                    clip: U64(fixture.clip.0),
                    name: Some("Owned pipe name".into()),
                },
                Edit::AddMarker {
                    time: I64(705_600),
                    label: "Owned pipe marker".into(),
                },
            ],
        },
    );
    let applied = fixture.rpc(edit.clone());
    assert!(
        matches!(&applied.result,Ok(Outcome::Edited{changed:true,operations,..}) if operations.len()==2)
    );
    let mut expected = original.clone();
    expected
        .timeline
        .rename_clip(fixture.clip, Some("Owned pipe name".into()))
        .unwrap();
    expected
        .timeline
        .add_marker(Time(705_600), "Owned pipe marker");
    assert_eq!(fixture.app.root_project(), &expected);
    let revision = fixture.app.doc.editor.revision();
    let edited_history = fixture.app.doc.editor.undo_id();
    assert_ne!(edited_history, original_history);
    assert_eq!(fixture.rpc(edit), applied);
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(fixture.app.doc.editor.revision(), revision);
    assert_eq!(fixture.app.doc.editor.undo_id(), edited_history);
    let undone = fixture.rpc(request(3, Some(document(&applied)), Command::Undo {}));
    assert!(matches!(
        &undone.result,
        Ok(Outcome::History {
            changed: true,
            can_undo: false,
            can_redo: true,
            ..
        })
    ));
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.doc.editor.undo_id(), original_history);
    let redone = fixture.rpc(request(4, Some(document(&undone)), Command::Redo {}));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(fixture.app.doc.editor.undo_id(), edited_history);

    let saved_path = fixture.path("owned-new.ctproj");
    // The document adopts the ordinary spelling of the pinned canonical parent.
    let approved_path = super::input_grants::ordinary_spelling(
        &std::fs::canonicalize(saved_path.parent().unwrap()).unwrap(),
    )
    .join(saved_path.file_name().unwrap());
    assert!(!approved_path.to_string_lossy().starts_with(r"\\?\"));
    super::grant_save(&mut fixture.app, saved_path.clone());
    assert!(fixture.app.automation.view().error.is_none());
    let grant = match fixture
        .rpc(request(5, None, Command::Grants {}))
        .result
        .unwrap()
    {
        Outcome::Grants {
            save: Some(id),
            export: None,
            export_profile: None,
            project: None,
            media: None,
            recording: None,
            lut: None,
            color_effect: None,
        } => id,
        other => panic!("expected only explicit save grant, got {other:?}"),
    };
    let save = request(6, Some(document(&redone)), Command::SaveAs { grant });
    let saved = fixture.rpc(save.clone());
    assert!(matches!(&saved.result, Ok(Outcome::Saved { .. })));
    assert_eq!(Project::load(&saved_path).unwrap(), expected);
    assert!(!fixture.app.doc.is_dirty());
    assert_eq!(
        fixture.app.doc.path.as_deref(),
        Some(approved_path.as_path())
    );
    let saved_bytes = std::fs::read(&saved_path).unwrap();
    assert_eq!(fixture.rpc(save), saved);
    assert_eq!(std::fs::read(&saved_path).unwrap(), saved_bytes);
    assert_eq!(fixture.app.doc.editor.undo_id(), edited_history);

    let blocked_path = fixture.path("appeared-after-grant.ctproj");
    super::grant_save(&mut fixture.app, blocked_path.clone());
    assert!(fixture.app.automation.view().error.is_none());
    let grant = match fixture
        .rpc(request(7, None, Command::Grants {}))
        .result
        .unwrap()
    {
        Outcome::Grants { save: Some(id), .. } => id,
        other => panic!("expected second explicit grant, got {other:?}"),
    };
    std::fs::write(&blocked_path, b"owned existing bytes must survive").unwrap();
    let before = (
        fixture.app.root_project().clone(),
        fixture.app.doc.path.clone(),
        fixture.app.doc.is_dirty(),
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
    );
    let refused = fixture.rpc(request(
        8,
        Some(document(&saved)),
        Command::SaveAs { grant },
    ));
    assert_eq!(refused.result.unwrap_err().code, Code::InvalidRequest);
    assert_eq!(
        (
            fixture.app.root_project().clone(),
            fixture.app.doc.path.clone(),
            fixture.app.doc.is_dirty(),
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id()
        ),
        before
    );
    assert_eq!(
        std::fs::read(&blocked_path).unwrap(),
        b"owned existing bytes must survive"
    );
    assert_eq!(std::fs::read(&saved_path).unwrap(), saved_bytes);
    fixture.close();
}

#[test]
fn actual_pipe_equal_content_editor_replacement_revokes_before_pending_edit() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.connect();
    let info = inspect(&mut fixture, 1);
    let original = fixture.app.root_project().clone();
    let history = fixture.app.doc.editor.undo_id();
    let revision = fixture.app.doc.editor.revision();
    let pending = request(
        2,
        Some(info.document),
        Command::EditBatch {
            operations: vec![Edit::RenameClip {
                clip: U64(fixture.clip.0),
                name: Some("must not publish".into()),
            }],
        },
    );
    // No UI-thread tick is allowed between queueing and replacing the owner.
    fixture.submit(pending);
    let replacement = fixture.app.doc.editor.clone();
    fixture.app.doc.editor = replacement;
    assert_eq!(fixture.app.doc.editor.revision(), revision);
    assert!(
        fixture.response().is_err(),
        "revocation closes the actual pipe rather than dispatching pending work"
    );
    assert!(!fixture.app.automation.view().enabled);
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.doc.editor.undo_id(), history);
    assert_eq!(fixture.app.doc.editor.revision(), revision);
    fixture.close();
}

mod hidden_session;
mod inputs;
mod recording;
mod timeline_edits;
