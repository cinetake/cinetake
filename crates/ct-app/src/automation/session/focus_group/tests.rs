//! Literal local/path guards before the existing UI navigation can run.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Group, Project, Time};
use serde_json::json;

fn picture() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([10, 30, 50, 255]),
        Time::ZERO,
        None,
    )
}
fn wrapper(timeline: Timeline) -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Group(Box::new(Group::new(timeline))),
        Time::ZERO,
        Some(Time::from_millis(2000)),
    )
}
fn request(session: &Session, app: &EditorApp, sequence: u64, clip: ClipId) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::FocusGroup { clip: U64(clip.0) },
    }
}
fn refused(session: &mut Session, app: &mut EditorApp, ctx: &Context, req: Request, code: Code) {
    let project = app.root_project().clone();
    let view = (
        app.doc.editor.path().to_vec(),
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let history = (
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    assert_eq!(
        session.dispatch(app, ctx, req).result.unwrap_err().code,
        code
    );
    assert_eq!(app.root_project(), &project);
    assert_eq!(
        (
            app.doc.editor.path().to_vec(),
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        view
    );
    assert_eq!(
        (
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
}

#[test]
fn focus_group_wire_and_guarded_local_path_admission() {
    let valid = json!({"command":"focus_group","clip":"18446744073709551615"});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Command>(valid.clone()).unwrap()).unwrap(),
        valid
    );
    assert!(serde_json::from_value::<Command>(json!({"command":"focus_group"})).is_err());
    for value in [
        json!(null),
        json!(1),
        json!("01"),
        json!("+1"),
        json!("-1"),
        json!("1.5"),
    ] {
        assert!(
            serde_json::from_value::<Command>(json!({"command":"focus_group","clip":value}))
                .is_err()
        );
    }
    let mut extra = valid;
    extra["path"] = json!([]);
    assert!(serde_json::from_value::<Command>(extra).is_err());
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|tag| tag == "focus_group")
    );
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let nongroup = project.timeline.insert_clip(0, picture()).unwrap();
    let mut child = Timeline::with_tracks(2);
    child.insert_clip(0, picture()).unwrap();
    let mut leaf = Timeline::with_tracks(1);
    leaf.insert_clip(0, picture()).unwrap();
    let inner = child.insert_clip(1, wrapper(leaf)).unwrap();
    let group = project.timeline.insert_clip(1, wrapper(child)).unwrap();
    let original = project.clone();
    app.doc = Document::new(project, None);
    let mut session = Session::new(&app, "focus-group-test-session".into()).unwrap();
    let mut missing = request(&session, &app, 1, group);
    missing.document = None;
    refused(&mut session, &mut app, &ctx, missing, Code::StaleDocument);
    let req = request(&session, &app, 2, nongroup);
    refused(&mut session, &mut app, &ctx, req, Code::InvalidEdit);
    let req = request(&session, &app, 3, ClipId(u64::MAX));
    refused(&mut session, &mut app, &ctx, req, Code::NotFound);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[1].locked = true);
    let req = request(&session, &app, 4, group);
    refused(&mut session, &mut app, &ctx, req, Code::Locked);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[1].locked = false);
    app.reopen_live_edit(None, "Human typing stays owned");
    let req = request(&session, &app, 5, group);
    refused(&mut session, &mut app, &ctx, req, Code::Busy);
    assert!(app.has_open_live_edit());
    app.finish_live_edit();
    // Only the checked destination LAST end is read; never call its unchecked
    // Timeline::end through GroupTabs on this explicit malformed fixture.
    app.doc.editor.apply_root_untracked(|p| {
        let ClipSource::Group(g) = &mut p.timeline.tracks[1].clips[0].source else {
            panic!()
        };
        g.timeline.tracks[0].clips[0].start = Time(i64::MAX);
        g.timeline.tracks[0].clips[0].duration = Time(1);
    });
    let req = request(&session, &app, 6, group);
    refused(&mut session, &mut app, &ctx, req, Code::InvalidEdit);
    app.doc.editor.apply_root_untracked(|p| {
        let ClipSource::Group(g) = &mut p.timeline.tracks[1].clips[0].source else {
            panic!()
        };
        g.timeline.tracks[0].clips[0].start = Time::ZERO;
        g.timeline.tracks[0].clips[0].duration = Time::from_millis(2000);
    });
    assert_eq!(app.root_project(), &original);
    let mut ambiguous = original.timeline.clone();
    let duplicate = ambiguous.tracks[1].clips[0].clone();
    ambiguous.tracks[0].clips.push(duplicate);
    assert_eq!(
        destination(&ambiguous, &[], group).unwrap_err().code,
        Code::InvalidEdit
    );
    assert_eq!(
        destination(&ambiguous, &[group], inner).unwrap_err().code,
        Code::InvalidEdit
    );
    assert_eq!(
        destination(&original.timeline, &[nongroup], inner)
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(
        destination(&original.timeline, &[ClipId(u64::MAX)], inner)
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    let mut deep = Timeline::with_tracks(1);
    deep.insert_clip(0, picture()).unwrap();
    let mut path = Vec::new();
    for _ in 0..MAX_GROUP_DEPTH {
        let mut parent = Timeline::with_tracks(1);
        let id = parent.insert_clip(0, wrapper(deep)).unwrap();
        path.insert(0, id);
        deep = parent;
    }
    assert!(deep.at_path(&path).is_some());
    assert_eq!(
        destination(&deep, &path, ClipId(1)).unwrap_err().code,
        Code::InvalidEdit
    );
    let stale = request(&session, &app, 7, group);
    crate::ui::groups::open(&mut app, group);
    refused(&mut session, &mut app, &ctx, stale, Code::StaleDocument);
    let replacement = app.doc.editor.clone();
    let previous = std::mem::replace(&mut app.doc.editor, replacement);
    let req = request(&session, &app, 8, inner);
    refused(&mut session, &mut app, &ctx, req, Code::WrongDocument);
    assert!(session.is_revoked());
    app.doc.editor = previous;
    let req = request(&session, &app, 8, inner);
    refused(&mut session, &mut app, &ctx, req, Code::Revoked);
}
