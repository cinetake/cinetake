use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipMarker, ClipSource, MarkerId, Project, Time};

#[test]
fn clip_marker_pages_observe_raw_order_duplicates_hidden_clocks_and_bounded_labels_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(100),
        ClipSource::Color([1, 2, 3, 255]),
        Time::from_millis(40),
        Some(Time::from_millis(1000)),
    );
    clip.markers = vec![
        ClipMarker {
            id: MarkerId(7),
            source_time: Time(-9),
            label: "é".repeat(600),
        },
        ClipMarker {
            id: MarkerId(7),
            source_time: Time(i64::MAX),
            label: "raw\0label".into(),
        },
    ];
    let clip = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.tracks[0].locked = true;
    app.doc = Document::new(project, None);
    app.state.selection = vec![clip];
    let before = app.root_project().clone();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let selection = app.state.selection.clone();
    let session = Session::new(&app, "raw-clip-marker-pages".into()).unwrap();
    let first = session
        .inspect_clip_markers(&app, U64(clip.0), 0, 1)
        .unwrap();
    let Outcome::ClipMarkersInfo {
        marker_count,
        markers,
        next_offset,
        document,
        ..
    } = first
    else {
        panic!("clip marker page")
    };
    assert_eq!(document, session.document_ref(&app));
    assert_eq!(marker_count, U64(2));
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0].id, U64(7));
    assert_eq!(markers[0].source_time, I64(-9));
    assert_eq!(markers[0].label, "é".repeat(512));
    assert!(markers[0].label_truncated);
    assert_eq!(next_offset, Some(U64(1)));
    let second = session
        .inspect_clip_markers(&app, U64(clip.0), 1, 64)
        .unwrap();
    assert!(
        matches!(second, Outcome::ClipMarkersInfo { marker_count: U64(2), markers, next_offset: None, .. }
        if markers.len() == 1 && markers[0].id == U64(7) && markers[0].source_time == I64(i64::MAX)
            && markers[0].label == "raw\0label" && !markers[0].label_truncated)
    );
    assert!(
        matches!(session.inspect_clip_markers(&app, U64(clip.0), u64::MAX, 1).unwrap(),
        Outcome::ClipMarkersInfo { markers, next_offset: None, .. } if markers.is_empty())
    );
    assert_eq!(
        session
            .inspect_clip_markers(&app, U64(clip.0), 0, 0)
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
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
    app.doc.editor.apply_untracked(|project| {
        let duplicate = project.timeline.tracks[0].clips[0].clone();
        project.timeline.tracks[1].clips.push(duplicate);
    });
    assert_eq!(
        session
            .inspect_clip_markers(&app, U64(clip.0), 0, 1)
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
}
