//! An authenticated client cannot replace or edit over a clean-model correction.
use super::*;
use crate::automation::{
    self,
    protocol::{
        API_VERSION, Code, Command, DocumentRef, Edit, Inspection, Outcome, Reply, Request, U64,
    },
    transport::Client,
};
use std::{
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Instant,
};

struct Service {
    app: EditorApp,
    ctx: Context,
    requests: Option<mpsc::SyncSender<Request>>,
    replies: mpsc::Receiver<Result<Reply, String>>,
    worker: Option<JoinHandle<()>>,
}

impl Service {
    fn new(mut app: EditorApp, ctx: Context) -> Self {
        automation::enable(&mut app, &ctx);
        assert!(app.automation.view().enabled);
        let endpoint = app.automation.view().endpoint.unwrap();
        let secret = app.automation.credential_secret().unwrap().to_owned();
        let (requests, input) = mpsc::sync_channel::<Request>(1);
        let (output, replies) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut client = match Client::connect(&endpoint, &secret) {
                Ok(client) => client,
                Err(error) => {
                    let _ = output.send(Err(error.to_string()));
                    return;
                }
            };
            while let Ok(request) = input.recv() {
                let result = client
                    .exchange(&serde_json::to_vec(&request).unwrap())
                    .map_err(|error| error.to_string())
                    .and_then(|bytes| {
                        serde_json::from_slice(&bytes).map_err(|error| error.to_string())
                    });
                let failed = result.is_err();
                if output.send(result).is_err() || failed {
                    break;
                }
            }
        });
        Self {
            app,
            ctx,
            requests: Some(requests),
            replies,
            worker: Some(worker),
        }
    }

    fn rpc(&mut self, request: Request) -> Reply {
        self.requests.as_ref().unwrap().send(request).unwrap();
        let began = Instant::now();
        loop {
            automation::tick(&mut self.app, &self.ctx);
            match self.replies.try_recv() {
                Ok(reply) => return reply.expect("owned authenticated service response"),
                Err(mpsc::TryRecvError::Disconnected) => {
                    panic!("owned client retired before reply")
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "owned client response must arrive"
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn retire(&mut self) -> bool {
        automation::disable(&mut self.app);
        self.requests = None;
        let began = Instant::now();
        loop {
            automation::tick(&mut self.app, &self.ctx);
            if self.worker.as_ref().is_none_or(JoinHandle::is_finished)
                && !self.app.automation.view().retiring
            {
                return self
                    .worker
                    .take()
                    .is_none_or(|worker| worker.join().is_ok());
            }
            if began.elapsed() >= Duration::from_secs(5) {
                return false;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        if !self.retire() {
            eprintln!(
                "owned draft-protection client/server did not retire inside observation window"
            );
        }
    }
}

fn request(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let request = Request {
        version: API_VERSION,
        sequence: U64(*sequence),
        document: document.cloned(),
        command,
    };
    *sequence += 1;
    request
}

fn inspect(service: &mut Service, sequence: &mut u64) -> Inspection {
    let request = request(
        sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = service.rpc(request).result.unwrap() else {
        panic!("read-only inspection expected")
    };
    page
}

fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

#[test]
fn authenticated_project_open_and_edit_preserve_hidden_unapplied_correction_until_human_resolution()
{
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    let saved_current = fixture._dir.path().join("current-transcript.ctproj");
    app.doc.save_as_new(&saved_current).unwrap();
    assert!(!app.doc.is_dirty());
    let saved_bytes = std::fs::read(&saved_current).unwrap();
    let source_bytes = std::fs::read(&fixture.path).unwrap();
    let source_modified = std::fs::metadata(&fixture.path)
        .unwrap()
        .modified()
        .unwrap();
    let target = fixture._dir.path().join("approved-replacement.ctproj");
    let mut replacement = Project::default();
    replacement.settings.canvas = [640, 360];
    replacement.save(&target).unwrap();
    let target_bytes = std::fs::read(&target).unwrap();
    let mut service = Service::new(app, ctx);
    automation::choose_project(&mut service.app, target.clone());
    assert!(service.app.automation.view().pending_input.is_some());
    automation::approve_input(&mut service.app);
    assert!(service.app.automation.view().error.is_none());
    let mut sequence = 1;
    let grants = request(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        project: Some(grant),
        ..
    } = service.rpc(grants).result.unwrap()
    else {
        panic!("explicit replacement/resource-set approval expected")
    };
    let saved_text = service.app.transcription_review.transcripts.text.clone();
    assert_eq!(
        saved_text,
        fixture.record.analysis.segments[0].reviewed_text
    );
    let correction = "  Human <correction>\nnot yet applied  ";
    service.app.transcription_review.transcripts.text = correction.into();
    close(&mut service.app);
    assert!(!service.app.transcription_review.transcripts.open);
    assert!(has_uncommitted_correction(&service.app));
    assert!(!transition_pending(&service.app));
    let before = service.app.root_project().clone();
    let before_history = history(&service.app);
    assert!(
        !before_history.3,
        "unapplied text is distinct from model dirty state"
    );
    let owner = service.app.doc.editor.owner();
    let settings = service.app.settings.clone();
    let displayed = service
        .app
        .transcription_review
        .transcripts
        .displayed
        .clone();
    let record = service.app.transcription_review.transcripts.record;
    let segment = service.app.transcription_review.transcripts.segment;
    let ui = (
        service.app.state.selection.clone(),
        service.app.state.playhead,
        service.app.state.timeline.range,
    );
    let read = inspect(&mut service, &mut sequence);
    assert!(read.busy);
    assert!(
        !service.app.automation.is_busy(),
        "no background job supplies this Busy guard"
    );
    let read_grants = request(&mut sequence, None, Command::Grants {});
    assert!(
        matches!(service.rpc(read_grants).result, Ok(Outcome::Grants { project: Some(id), .. }) if id == grant)
    );
    let status = request(
        &mut sequence,
        Some(&read.document),
        Command::JobStatus { job: U64(u64::MAX) },
    );
    assert_eq!(
        service.rpc(status).result.unwrap_err().code,
        Code::NotFound,
        "status reads do not become Busy"
    );
    let edit = request(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![Edit::RenameClip {
                clip: U64(ui.0[0].0),
                name: Some("must not apply".into()),
            }],
        },
    );
    assert_eq!(service.rpc(edit).result.unwrap_err().code, Code::Busy);
    let blocked_open = request(
        &mut sequence,
        Some(&read.document),
        Command::ProjectOpen { grant },
    );
    let refused = service.rpc(blocked_open.clone());
    assert_eq!(refused.result.as_ref().unwrap_err().code, Code::Busy);
    assert_eq!(
        service.rpc(blocked_open.clone()),
        refused,
        "exact refusal retry is inert"
    );
    assert_eq!(service.app.root_project(), &before);
    assert_eq!(service.app.doc.editor.owner(), owner);
    assert_eq!(history(&service.app), before_history);
    assert_eq!(service.app.settings, settings);
    assert_eq!(
        service.app.transcription_review.transcripts.text,
        correction
    );
    assert_eq!(
        service.app.transcription_review.transcripts.displayed,
        displayed
    );
    assert_eq!(service.app.transcription_review.transcripts.record, record);
    assert_eq!(
        service.app.transcription_review.transcripts.segment,
        segment
    );
    assert_eq!(
        (
            service.app.state.selection.clone(),
            service.app.state.playhead,
            service.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(std::fs::read(&saved_current).unwrap(), saved_bytes);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), source_bytes);
    assert_eq!(
        std::fs::metadata(&fixture.path)
            .unwrap()
            .modified()
            .unwrap(),
        source_modified
    );
    // A human-owned question also holds mutations after the text itself returns
    // to saved. These are the real local controller helpers, never a wire setter.
    assert!(intercept_request(
        &mut service.app,
        &crate::app::Pending::NewProject
    ));
    let pending = document_leave::pending(&service.app).unwrap();
    service.app.transcription_review.transcripts.text = saved_text;
    assert!(!has_uncommitted_correction(&service.app));
    assert!(transition_pending(&service.app));
    assert!(service.app.state.pending.is_none());
    let read = inspect(&mut service, &mut sequence);
    assert!(read.busy);
    let edit = request(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![Edit::RenameClip {
                clip: U64(ui.0[0].0),
                name: Some("still must not apply".into()),
            }],
        },
    );
    assert_eq!(service.rpc(edit).result.unwrap_err().code, Code::Busy);
    assert!(document_leave::keep(&mut service.app, &pending));
    assert!(!transition_pending(&service.app));
    assert!(!has_uncommitted_correction(&service.app));
    assert_eq!(service.app.root_project(), &before);
    assert_eq!(history(&service.app), before_history);
    let fresh = inspect(&mut service, &mut sequence);
    assert!(!fresh.busy);
    assert_eq!(
        service.rpc(blocked_open),
        refused,
        "a past Busy receipt does not become an Open after consent"
    );
    let open = request(
        &mut sequence,
        Some(&fresh.document),
        Command::ProjectOpen { grant },
    );
    assert_eq!(
        service.rpc(open).result,
        Ok(Outcome::Opened {
            session_revoked: true
        }),
        "ordinary Open acknowledges before session revocation"
    );
    assert_ne!(service.app.doc.editor.owner(), owner);
    assert_eq!(service.app.root_project(), &replacement);
    assert!(!service.app.doc.is_dirty());
    assert!(!service.app.doc.editor.can_undo());
    assert!(!service.app.automation.view().enabled);
    assert_eq!(service.app.settings, settings);
    assert_eq!(std::fs::read(&target).unwrap(), target_bytes);
    assert_eq!(std::fs::read(&saved_current).unwrap(), saved_bytes);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), source_bytes);
    assert_eq!(
        std::fs::metadata(&fixture.path)
            .unwrap()
            .modified()
            .unwrap(),
        source_modified
    );
    assert!(
        service.retire(),
        "authenticated client and revoked server retire before cleanup"
    );
}
