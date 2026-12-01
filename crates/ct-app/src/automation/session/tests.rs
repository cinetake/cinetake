use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipId, ClipSource, Group, Project, Time, Timeline};

fn fixture() -> (Context, EditorApp, ClipId, ClipId, ClipId) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    let clip = || {
        Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([20, 40, 60, 255]),
            Time::ZERO,
            None,
        )
    };
    let first = project.timeline.insert_clip(0, clip()).unwrap();
    let second = project.timeline.insert_clip(1, clip()).unwrap();
    let mut inner = Timeline::with_tracks(1);
    inner.insert_clip(0, clip()).unwrap();
    let group = project
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(inner))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    (ctx, app, first, second, group)
}

fn session(app: &EditorApp) -> Session {
    Session::new(app, "test-document-grant-123".into()).unwrap()
}

fn request(session: &Session, app: &EditorApp, sequence: u64, command: Command) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command,
    }
}

fn name(id: ClipId, value: &str) -> Edit {
    Edit::RenameClip {
        clip: U64(id.0),
        name: Some(value.into()),
    }
}

fn code(reply: Reply) -> Code {
    reply.result.unwrap_err().code
}

#[test]
fn decimal_strings_and_wire_bounds_do_not_round_large_ids_or_ticks() {
    assert_eq!(
        serde_json::to_string(&U64(u64::MAX)).unwrap(),
        "\"18446744073709551615\""
    );
    assert_eq!(
        serde_json::from_str::<U64>("\"18446744073709551615\"").unwrap(),
        U64(u64::MAX)
    );
    assert_eq!(
        serde_json::from_str::<I64>("\"-9223372036854775808\"").unwrap(),
        I64(i64::MIN)
    );
    for invalid in [
        "1",
        "\"01\"",
        "\"+1\"",
        "\"-0\"",
        "\"18446744073709551616\"",
    ] {
        assert!(serde_json::from_str::<U64>(invalid).is_err());
    }
    assert!(serde_json::from_str::<I64>("\"-0\"").is_err());
    assert_eq!(
        decode_request(&vec![b' '; MAX_MESSAGE_BYTES + 1])
            .unwrap_err()
            .code,
        Code::ResourceLimit
    );
    let wire = br#"{"version":1,"sequence":"1","document":null,"command":{"command":"capabilities"},"path":"C:/private"}"#;
    assert_eq!(decode_request(wire).unwrap_err().code, Code::InvalidRequest);
    let capabilities = Capabilities::default();
    assert!(!capabilities.file_access && capabilities.project_open);
    assert_eq!(capabilities.recording, cfg!(windows));
}

#[test]
fn a_locked_later_operation_rolls_back_the_whole_batch_and_rename_noop_has_no_history() {
    let (ctx, mut app, first, second, _) = fixture();
    app.doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[1].locked = true);
    let mut session = session(&app);
    let before = app.root_project().clone();
    let revision = app.doc.editor.revision();
    let req = request(
        &session,
        &app,
        1,
        Command::EditBatch {
            operations: vec![name(first, "must roll back"), name(second, "locked")],
        },
    );
    let failure = session.dispatch(&mut app, &ctx, req).result.unwrap_err();
    assert_eq!(failure.code, Code::Locked);
    assert_eq!(failure.operation, Some(1));
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.revision(), revision);
    assert!(!app.doc.editor.can_undo());
    let req = request(
        &session,
        &app,
        2,
        Command::EditBatch {
            operations: vec![Edit::RenameClip {
                clip: U64(first.0),
                name: None,
            }],
        },
    );
    assert!(matches!(
        session.dispatch(&mut app, &ctx, req).result.unwrap(),
        Outcome::Edited { changed: false, .. }
    ));
    assert_eq!(app.doc.editor.revision(), revision);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn exact_retry_reuses_one_atomic_edit_and_ui_history_undo_redo_restores_it() {
    let (ctx, mut app, first, _, _) = fixture();
    let mut session = session(&app);
    let original = app.root_project().clone();
    let req = request(
        &session,
        &app,
        1,
        Command::EditBatch {
            operations: vec![
                name(first, "renamed"),
                Edit::AddMarker {
                    time: I64(44_100),
                    label: "chapter".into(),
                },
            ],
        },
    );
    let reply = session.dispatch(&mut app, &ctx, req.clone());
    assert!(
        matches!(&reply.result, Ok(Outcome::Edited { changed: true, operations, .. }) if operations.len() == 2)
    );
    let edited = app.root_project().clone();
    let revision = app.doc.editor.revision();
    assert_eq!(session.dispatch(&mut app, &ctx, req.clone()), reply);
    assert_eq!(app.doc.editor.revision(), revision);
    let mut conflict = req;
    conflict.command = Command::Undo {};
    assert_eq!(
        code(session.dispatch(&mut app, &ctx, conflict)),
        Code::RetryConflict
    );
    let req = request(&session, &app, 2, Command::Undo {});
    assert!(matches!(
        session.dispatch(&mut app, &ctx, req).result.unwrap(),
        Outcome::History { changed: true, .. }
    ));
    assert_eq!(app.root_project(), &original);
    assert!(
        !app.doc.editor.can_undo(),
        "the whole batch was one history entry"
    );
    let req = request(&session, &app, 3, Command::Redo {});
    assert!(matches!(
        session.dispatch(&mut app, &ctx, req).result.unwrap(),
        Outcome::History { changed: true, .. }
    ));
    assert_eq!(app.root_project(), &edited);
}

#[test]
fn revision_focus_live_edit_and_equal_numbered_owner_replacement_refuse_safely() {
    let (ctx, mut app, first, _, group) = fixture();
    let mut session = session(&app);
    let stale = request(
        &session,
        &app,
        1,
        Command::EditBatch {
            operations: vec![name(first, "remote")],
        },
    );
    app.doc
        .editor
        .apply_edit("human", |p| {
            p.timeline.rename_clip(first, Some("human".into()))
        })
        .unwrap();
    assert_eq!(
        code(session.dispatch(&mut app, &ctx, stale)),
        Code::StaleDocument
    );
    let stale = request(
        &session,
        &app,
        2,
        Command::EditBatch {
            operations: vec![name(first, "remote")],
        },
    );
    assert!(app.doc.editor.focus(vec![group]));
    assert_eq!(
        code(session.dispatch(&mut app, &ctx, stale)),
        Code::StaleDocument
    );
    assert!(app.doc.editor.focus(vec![]));
    app.reopen_live_edit(None, "human live edit");
    let req = request(
        &session,
        &app,
        3,
        Command::EditBatch {
            operations: vec![name(first, "remote")],
        },
    );
    assert_eq!(code(session.dispatch(&mut app, &ctx, req)), Code::Busy);
    app.finish_live_edit();
    let replacement = app.doc.editor.clone();
    let previous = std::mem::replace(&mut app.doc.editor, replacement);
    assert!(!session.observe(&app));
    app.doc.editor = previous;
    let req = request(&session, &app, 4, Command::Capabilities {});
    assert_eq!(code(session.dispatch(&mut app, &ctx, req)), Code::Revoked);
    assert_eq!(
        app.project().timeline.clip(first).unwrap().name.as_deref(),
        Some("human")
    );
}

#[test]
fn ledger_count_and_total_serialized_bytes_expire_receipts_without_reexecution() {
    let (ctx, mut app, first, _, _) = fixture();
    let mut session = session(&app);
    let initial = request(&session, &app, 1, Command::Capabilities {});
    for seq in 1..=130 {
        let req = request(&session, &app, seq, Command::Capabilities {});
        assert!(session.dispatch(&mut app, &ctx, req).result.is_ok());
    }
    assert!(session.records.len() <= MAX_LEDGER_RECORDS);
    assert_eq!(
        code(session.dispatch(&mut app, &ctx, initial)),
        Code::RetryExpired
    );
    let payload = "x".repeat(MAX_TEXT_BYTES);
    for seq in 131..=170 {
        let req = request(
            &session,
            &app,
            seq,
            Command::EditBatch {
                operations: vec![name(first, &payload); MAX_BATCH],
            },
        );
        assert!(session.dispatch(&mut app, &ctx, req).result.is_ok());
    }
    assert!(session.retained_bytes <= MAX_LEDGER_BYTES);
    assert!(
        session.records.len() < 40,
        "byte bound must evict before the 128-record bound"
    );
    let before = app.doc.editor.revision();
    let expired = request(
        &session,
        &app,
        131,
        Command::EditBatch {
            operations: vec![name(first, &payload); MAX_BATCH],
        },
    );
    assert_eq!(
        code(session.dispatch(&mut app, &ctx, expired)),
        Code::RetryExpired
    );
    assert_eq!(app.doc.editor.revision(), before);
}

/// One moving-picture clip with existing history, selected as a human would.
#[cfg(windows)]
fn human_review_fixture() -> (Context, EditorApp, ClipId) {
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
                ClipSource::Media {
                    media: ct_model::MediaId(901),
                    video_stream: Some(3),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    app.doc
        .editor
        .apply_edit("Existing human history", |project| {
            project.timeline.tracks[0].clips[0].name = Some("Human history".into());
            Ok(())
        })
        .unwrap();
    app.set_selection(vec![clip]);
    (ctx, app, clip)
}

#[cfg(windows)]
fn history_state(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

#[cfg(windows)]
fn marker(label: &str) -> Command {
    Command::EditBatch {
        operations: vec![Edit::AddMarker {
            time: I64(705_600),
            label: label.into(),
        }],
    }
}

/// Opens a human custom-color review draft on `clip`, as the UI does.
#[cfg(windows)]
fn open_human_custom_color_review(app: &mut EditorApp, clip: ClipId) {
    let effect = ct_model::custom_color::CustomColorPackage::parse(
        &serde_json::to_vec(&serde_json::json!({
            "version":1,"profile":"clip-color-v1","name":"Generated tuned review",
            "author":"Generated fixture","license":"Generated declaration only",
            "expression":"rgb","parameters":[],"required_capabilities":["clip-color"]
        }))
        .unwrap(),
    )
    .unwrap()
    .defaults();
    crate::custom_color::open_review(app, clip, effect).unwrap();
    assert!(app.custom_color.is_open());
}

#[cfg(windows)]
#[test]
fn edits_and_history_refuse_an_open_custom_color_review_without_discarding_its_draft() {
    let (ctx, mut app, clip) = human_review_fixture();
    // The opened draft stands for parameters a human tuned without Apply yet.
    open_human_custom_color_review(&mut app, clip);
    let mut session = session(&app);
    let before = app.root_project().clone();
    let history = history_state(&app);
    let commands = [marker("must wait"), Command::Undo {}];
    for (sequence, command) in commands.into_iter().enumerate() {
        let req = request(&session, &app, sequence as u64 + 1, command);
        assert_eq!(code(session.dispatch(&mut app, &ctx, req)), Code::Busy);
        assert!(app.custom_color.is_open(), "the human draft stays open");
        assert_eq!(app.root_project(), &before);
        assert_eq!(history_state(&app), history);
    }
    // A real selection change is the human closing the review; then it admits.
    app.set_selection(Vec::new());
    assert!(!app.custom_color.is_open());
    app.set_selection(vec![clip]);
    let req = request(&session, &app, 3, marker("after review"));
    assert!(matches!(
        session.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
}

#[cfg(windows)]
#[test]
fn edits_refuse_an_open_screenshot_tutorial_like_view_moves_do() {
    let (ctx, mut app, _) = human_review_fixture();
    crate::screenshot_tutorial::open(&mut app);
    assert!(app.screenshot_tutorial.is_open());
    let mut session = session(&app);
    let before = app.root_project().clone();
    let history = history_state(&app);
    let req = request(&session, &app, 1, marker("must wait"));
    assert_eq!(code(session.dispatch(&mut app, &ctx, req)), Code::Busy);
    assert!(app.screenshot_tutorial.is_open());
    assert_eq!(app.root_project(), &before);
    assert_eq!(history_state(&app), history);
}

/// The shared UI arbitration is also the human takes workspace admission, which
/// keeps its own rules for human reviews (Record take with Ready silence results
/// stays allowed). Only automation entry points add the human review owners.
#[cfg(windows)]
#[test]
fn human_review_owners_refuse_automation_without_widening_the_shared_takes_gate() {
    let (_ctx, mut app, clip) = human_review_fixture();
    assert!(mutation_ready(&app).is_ok());
    assert!(automation_mutation_ready(&app).is_ok());
    open_human_custom_color_review(&mut app, clip);
    assert!(mutation_ready(&app).is_ok(), "shared takes gate unchanged");
    let refused = automation_mutation_ready(&app).unwrap_err();
    assert_eq!(refused.code, Code::Busy);
    // Inspection reports the same automation gate to the client.
    let session = session(&app);
    assert!(session.inspect(&app, 0, 0, 1).busy);
}
