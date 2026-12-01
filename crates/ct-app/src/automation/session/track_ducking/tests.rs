//! Raw saved values, strict DTOs and inert approved-session read ownership.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{ClipId, Project, Time};
use egui::Context;
use serde_json::json;

fn request(session: &Session, app: &EditorApp, sequence: u64) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::InspectTracks {
            offset: U64(0),
            limit: 64,
        },
    }
}
fn page(reply: &Reply) -> &TracksInspection {
    let Outcome::TracksInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("stored track inspection expected")
    };
    inspection
}
fn read(session: &mut Session, app: &mut EditorApp, ctx: &Context, request: Request) -> Reply {
    let before = app.root_project().clone();
    let history = (
        app.doc.editor.owner(),
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
        app.doc.editor.path().to_vec(),
        app.has_open_live_edit(),
    );
    let reply = session.dispatch(app, ctx, request);
    assert_eq!(app.root_project(), &before);
    assert_eq!(
        (
            app.doc.editor.owner(),
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty(),
        ),
        history
    );
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range,
            app.doc.editor.path().to_vec(),
            app.has_open_live_edit(),
        ),
        ui
    );
    reply
}

#[test]
fn track_ducking_raw_strict_wire_busy_locked_retry_and_reused_owner_are_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let legacy = json!({"id":"1","track_index":"0","name":null,
        "name_truncated":false,"locked":true,"hidden":false,"muted":false,"clip_count":"0"});
    let old: TrackInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.ducking, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    let raw = Ducking {
        depth_db: -0.0,
        threshold_db: -90.0,
        attack_ms: -1.0,
        release_ms: 9000.0,
    };
    let finite = json!({"state":"finite","depth_db":"-0","threshold_db":"-90",
        "attack_ms":"-1","release_ms":"9000"});
    assert_eq!(serde_json::to_value(inspect(Some(&raw))).unwrap(), finite);
    for value in [
        json!({"state":"none"}),
        finite.clone(),
        json!({"state":"invalid"}),
    ] {
        let decoded: TrackDuckingInfo = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), value);
        let mut row = legacy.clone();
        row["ducking"] = value;
        assert_eq!(
            serde_json::from_value::<TrackInfo>(row).unwrap().ducking,
            Some(decoded)
        );
    }
    for field in ["depth_db", "threshold_db", "attack_ms", "release_ms"] {
        let mut missing = finite.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<TrackDuckingInfo>(missing).is_err());
        for bad in [
            json!(0),
            json!("1.0"),
            json!("NaN"),
            json!("inf"),
            json!("0".repeat(65)),
            json!(null),
        ] {
            let mut malformed = finite.clone();
            malformed[field] = bad;
            assert!(serde_json::from_value::<TrackDuckingInfo>(malformed).is_err());
        }
    }
    for malformed in [
        json!({"state":"none","depth_db":"1"}),
        json!({"state":"invalid","path":"x"}),
    ] {
        assert!(serde_json::from_value::<TrackDuckingInfo>(malformed).is_err());
    }
    for invalid in [
        Ducking {
            depth_db: f32::NAN,
            ..raw
        },
        Ducking {
            threshold_db: f32::NAN,
            ..raw
        },
        Ducking {
            attack_ms: f32::NAN,
            ..raw
        },
        Ducking {
            release_ms: f32::NAN,
            ..raw
        },
    ] {
        assert_eq!(inspect(Some(&invalid)), TrackDuckingInfo::Invalid {});
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.timeline.add_track(2);
    project.timeline.tracks[0].locked = true;
    project.timeline.tracks[1].locked = true;
    project.timeline.tracks[1].ducking = Some(raw);
    project.timeline.tracks[2].ducking = Some(Ducking {
        depth_db: f32::INFINITY,
        ..raw
    });
    app.doc = Document::new(project, None);
    app.state.selection = vec![ClipId(555)];
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(3), Time(17)));
    let undo_id = app.doc.editor.undo_id();
    app.reopen_live_edit(undo_id, "Ducking inspection keeps human typing");
    app.state.show_about = true;
    let mut session = Session::new(&app, "track-ducking-read-test".into()).unwrap();
    let first_request = request(&session, &app, 1);
    let first = read(&mut session, &mut app, &ctx, first_request.clone());
    let rows = &page(&first).tracks;
    assert_eq!(rows.len(), 3);
    assert!(rows[0].locked && rows[1].locked);
    assert_eq!(rows[0].ducking, Some(TrackDuckingInfo::None {}));
    assert_eq!(
        serde_json::to_value(rows[1].ducking.as_ref().unwrap()).unwrap(),
        finite
    );
    assert_eq!(rows[2].ducking, Some(TrackDuckingInfo::Invalid {}));
    assert_eq!(
        app.root_project().timeline.tracks[1]
            .ducking
            .unwrap()
            .depth_db
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert!(app.has_open_live_edit());
    let stale_ref = page(&first).document.clone();
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[1].ducking = None);
    assert_eq!(read(&mut session, &mut app, &ctx, first_request), first);
    let mut stale = request(&session, &app, 2);
    stale.document = Some(stale_ref);
    assert_eq!(
        read(&mut session, &mut app, &ctx, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let fresh = request(&session, &app, 3);
    let fresh = read(&mut session, &mut app, &ctx, fresh);
    assert_eq!(
        page(&fresh).tracks[1].ducking,
        Some(TrackDuckingInfo::None {})
    );
    assert!(app.has_open_live_edit());
    app.finish_live_edit(); // Explicit fixture teardown, never inspection behavior.
    app.state.show_about = false;
    let counters = (
        app.doc.editor.identity_epoch(),
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
    );
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(
        (
            app.doc.editor.identity_epoch(),
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id()
        ),
        counters
    );
    for (sequence, expected) in [(4, Code::WrongDocument), (5, Code::Revoked)] {
        let req = request(&session, &app, sequence);
        assert_eq!(
            read(&mut session, &mut app, &ctx, req)
                .result
                .unwrap_err()
                .code,
            expected
        );
    }
}
