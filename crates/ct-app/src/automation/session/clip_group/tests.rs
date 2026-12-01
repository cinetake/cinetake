//! The raw saved Group response does not grant local placement or validate children.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{ClipId, Group, Project, Time, Timeline};
use egui::Context;
use serde_json::json;

fn picture(id: u64) -> Clip {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([10, 20, 30, 255]),
        Time::ZERO,
        None,
    );
    clip.id = ClipId(id);
    clip
}
fn req(session: &Session, app: &EditorApp, sequence: u64) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    }
}
fn read(session: &mut Session, app: &mut EditorApp, ctx: &Context, request: Request) -> Reply {
    let original = app.root_project().clone();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let ui = (
        app.state.selection.clone(),
        app.state.timeline.captions.selected,
        app.state.playhead,
        app.state.timeline.range,
        app.doc.editor.path().to_vec(),
        app.has_open_live_edit(),
    );
    let result = session.dispatch(app, ctx, request);
    assert_eq!(app.root_project(), &original);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.timeline.captions.selected,
            app.state.playhead,
            app.state.timeline.range,
            app.doc.editor.path().to_vec(),
            app.has_open_live_edit()
        ),
        ui
    );
    result
}

#[test]
fn clip_group_required_raw_summary_and_busy_locked_inspection_preserve_unknowns_and_history() {
    let legacy = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"352800000"});
    let row: ClipInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(row.group, None);
    assert_eq!(serde_json::to_value(row).unwrap(), legacy);
    let wire = json!({"state":"group","track_count":"2","clip_count":"1","canvas_override":[0,4294967295u32],"timeline_end":{"state":"known","time":"-7"}});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<ClipGroupInfo>(wire.clone()).unwrap())
            .unwrap(),
        wire
    );
    for key in [
        "track_count",
        "clip_count",
        "canvas_override",
        "timeline_end",
    ] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<ClipGroupInfo>(bad).is_err());
    }
    for canvas in [
        json!([1]),
        json!([1, 2, 3]),
        json!([-1, 2]),
        json!([1.5, 2]),
    ] {
        let mut bad = wire.clone();
        bad["canvas_override"] = canvas;
        assert!(serde_json::from_value::<ClipGroupInfo>(bad).is_err());
    }
    assert!(
        serde_json::from_value::<ClipGroupInfo>(json!({"state":"not_group","track_count":"0"}))
            .is_err()
    );
    assert_eq!(
        serde_json::to_value(ClipGroupInfo::NotGroup {}).unwrap(),
        json!({"state":"not_group"})
    );

    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let mut deeper = Timeline::with_tracks(1);
    let mut malformed_child = picture(90);
    malformed_child.start = Time(i64::MAX);
    deeper.tracks[0].clips.push(malformed_child);
    let mut direct = Timeline::with_tracks(2);
    let mut child_wrapper = picture(80);
    child_wrapper.source = ClipSource::Group(Box::new(Group::new(deeper)));
    direct.tracks[0].clips.push(child_wrapper);
    let mut group = picture(40);
    group.source = ClipSource::Group(Box::new(Group {
        timeline: direct,
        canvas: Some([0, u32::MAX]),
    }));
    project.timeline.tracks[0].clips.push(group);
    project.timeline.tracks[1].clips.push(picture(50));
    project.timeline.tracks[0].locked = true;
    app.doc = Document::new(project, None);
    app.state.selection = vec![ClipId(40)];
    app.reopen_live_edit(None, "Group read retains typing");
    let mut session = Session::new(&app, "clip-group-read-test".into()).unwrap();
    let request = req(&session, &app, 1);
    let reply = read(&mut session, &mut app, &ctx, request.clone());
    let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
        panic!()
    };
    assert_eq!(page.clips.len(), 2);
    assert_eq!(
        page.clips[0].group,
        Some(ClipGroupInfo::Group {
            track_count: U64(2),
            clip_count: U64(1),
            canvas_override: MediaNullable::Value([0, u32::MAX]),
            timeline_end: TimelineEndInfo::Known {
                time: I64(Time::from_millis(2000).ticks())
            },
        }),
        "direct counts/end do not recursively validate the malformed deeper child"
    );
    assert_eq!(page.clips[1].group, Some(ClipGroupInfo::NotGroup {}));
    assert_eq!(read(&mut session, &mut app, &ctx, request), reply);
    app.doc.editor.apply_root_untracked(|p| {
        let ClipSource::Group(group) = &mut p.timeline.tracks[0].clips[0].source else {
            panic!()
        };
        group.canvas = None;
        group.timeline.tracks[0].clips[0].start = Time(i64::MAX);
    });
    let request = req(&session, &app, 2);
    let reply = read(&mut session, &mut app, &ctx, request);
    let Outcome::Inspection(page) = reply.result.unwrap() else {
        panic!()
    };
    assert_eq!(
        page.clips[0].group,
        Some(ClipGroupInfo::Group {
            track_count: U64(2),
            clip_count: U64(1),
            canvas_override: MediaNullable::None,
            timeline_end: TimelineEndInfo::Invalid {}
        })
    );
    assert!(app.has_open_live_edit());
    app.finish_live_edit(); // Explicit generated teardown only.
}
