//! Read-only paging over stored rows, including invalid/duplicate saved metadata.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipSource, Project, Time, Timeline, TrackId};
use serde_json::json;

fn request(session: &Session, app: &EditorApp, sequence: u64, offset: u64, limit: u32) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::InspectTracks {
            offset: U64(offset),
            limit,
        },
    }
}
fn page(reply: &Reply) -> &TracksInspection {
    let Outcome::TracksInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("focused stored tracks expected")
    };
    inspection
}

#[test]
fn inspect_tracks_bounded_utf8_raw_ids_busy_locked_protocol_retry_and_reused_owner_are_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(66);
    for (index, track) in project.timeline.tracks.iter_mut().enumerate() {
        track.id = TrackId(u64::MAX - index as u64);
        track.locked = index % 2 == 0;
        track.hidden = index % 3 == 0;
        track.muted = index % 5 == 0;
        track.name = Some(format!("Stored track {index}"));
    }
    project.timeline.tracks[0].name = None;
    project.timeline.tracks[1].name = Some(String::new());
    project.timeline.tracks[1].id = TrackId(9_007_199_254_740_993);
    project.timeline.tracks[2].name = Some(format!("{}x", "界".repeat(342)));
    project.timeline.tracks[2].id = project.timeline.tracks[0].id;
    project.timeline.tracks[2].clips.push(Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([1, 2, 3, 255]),
        Time::ZERO,
        None,
    ));
    app.doc = Document::new(project, None);
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(5), Time(17)));
    let mut session = Session::new(&app, "inspect-track-test-document".into()).unwrap();
    app.reopen_live_edit(None, "Keep this human gesture open");
    app.state.show_about = true;
    let before = app.root_project().clone();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let selection = app.state.selection.clone();
    let mut no_ref = request(&session, &app, 1, 0, 64);
    no_ref.document = None;
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, no_ref)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let first = request(&session, &app, 2, 0, 64);
    let initial = session.dispatch(&mut app, &ctx, first.clone());
    let info = page(&initial);
    assert_eq!(info.track_count, U64(66));
    assert_eq!(info.tracks.len(), 64);
    assert_eq!(info.next_offset, Some(U64(64)));
    assert_eq!(
        info.tracks[0],
        TrackInfo {
            id: U64(u64::MAX),
            track_index: U64(0),
            name: None,
            name_truncated: false,
            locked: true,
            hidden: true,
            muted: true,
            clip_count: U64(0),
            gain: Some(TrackGain::from_saved(1.0)),
            camera_exempt: Some(false),
            ducking: Some(TrackDuckingInfo::None {}),
            height: Some(TrackHeight::None),
            magnetic: Some(false),
        }
    );
    assert_eq!(info.tracks[1].id, U64(9_007_199_254_740_993));
    assert_eq!(info.tracks[1].name, Some(String::new()));
    assert!(!info.tracks[1].name_truncated);
    assert_eq!(
        info.tracks[2].id, info.tracks[0].id,
        "duplicate saved IDs remain separate stored rows"
    );
    assert_eq!(info.tracks[2].track_index, U64(2));
    assert_eq!(info.tracks[2].name, Some("界".repeat(341)));
    assert_eq!(info.tracks[2].name.as_ref().unwrap().len(), 1023);
    assert!(info.tracks[2].name_truncated);
    assert_eq!(info.tracks[2].clip_count, U64(1));
    let wire = serde_json::to_value(&initial).unwrap();
    assert_eq!(wire["result"]["Ok"]["kind"], "tracks_info");
    assert_eq!(
        serde_json::to_value(&info.tracks[0])
            .unwrap()
            .as_object()
            .unwrap()
            .len(),
        13
    );
    assert_eq!(
        serde_json::to_value(&info.tracks[0]).unwrap()["id"],
        "18446744073709551615"
    );
    let tail = request(&session, &app, 3, 64, 64);
    let tail = session.dispatch(&mut app, &ctx, tail);
    assert_eq!(page(&tail).tracks.len(), 2);
    assert_eq!(page(&tail).tracks[0].track_index, U64(64));
    assert_eq!(page(&tail).next_offset, None);
    for (sequence, offset) in [(4, 66), (5, u64::MAX)] {
        let req = request(&session, &app, sequence, offset, 64);
        let reply = session.dispatch(&mut app, &ctx, req);
        assert!(page(&reply).tracks.is_empty());
        assert_eq!(page(&reply).track_count, U64(66));
        assert_eq!(page(&reply).next_offset, None);
    }
    for (sequence, limit) in [(6, 0), (7, 65)] {
        let req = request(&session, &app, sequence, 0, limit);
        assert_eq!(
            session
                .dispatch(&mut app, &ctx, req)
                .result
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    assert_eq!(
        session.dispatch(&mut app, &ctx, first),
        initial,
        "same sequence/request reuses exact old bounded receipt"
    );
    for command in [
        json!({"command":"inspect_tracks","offset":"01","limit":1}),
        json!({"command":"inspect_tracks","offset":0,"limit":1}),
        json!({"command":"inspect_tracks","offset":"-1","limit":1}),
        json!({"command":"inspect_tracks","limit":1}),
        json!({"command":"inspect_tracks","offset":"0","limit":1,"path":"forbidden"}),
    ] {
        assert!(
            serde_json::from_value::<Command>(command.clone()).is_err(),
            "{command}"
        );
    }
    assert_eq!(app.root_project(), &before);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.state.playhead, Time(19));
    assert_eq!(app.state.timeline.range, Some((Time(5), Time(17))));
    assert!(
        app.has_open_live_edit(),
        "read must not finish human typing even while Busy"
    );
    app.finish_live_edit();
    app.state.show_about = false;
    let replacement = app.doc.editor.clone();
    let old = std::mem::replace(&mut app.doc.editor, replacement);
    assert!(!session.observe(&app));
    app.doc.editor = old;
    let before = app.root_project().clone();
    let req = request(&session, &app, 8, 0, 1);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::Revoked
    );
    assert_eq!(
        app.root_project(),
        &before,
        "returning numeric owner/history cannot revive approval"
    );
}
