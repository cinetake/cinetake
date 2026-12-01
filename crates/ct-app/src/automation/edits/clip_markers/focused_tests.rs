//! SOURCE_ONLY_UNCOMPILED_UNRUN: register as a separate automation test module.
//! Requires the three clip-marker Edit arms in the focused_scope admission list.
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
    settings::Settings,
};
use ct_model::{Clip, ClipMarker, ClipSource, Group, MarkerId, Project, Time, Timeline};
use egui::Context;

fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

#[test]
fn clip_marker_focused_edits_refuse_stale_group_wrappers_before_any_change() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut child = Timeline::with_tracks(1);
    let mut picture = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([40, 80, 120, 255]),
        Time::ZERO,
        Some(Time::from_millis(2000)),
    );
    picture.markers.push(ClipMarker {
        id: MarkerId(11),
        source_time: Time::from_millis(100),
        label: "retained child marker".into(),
    });
    let clip = child.insert_clip(0, picture).unwrap();
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    assert!(app.doc.editor.focus(vec![group]));
    app.state.selection = vec![clip];
    app.state.playhead = Time(7);
    app.state.timeline.range = Some((Time(1), Time(8)));
    let view = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
        app.doc.editor.path().to_vec(),
    );
    let original = app.root_project().clone();
    let original_history = history(&app);
    let added = edits::apply(
        &mut app,
        &[Edit::AddClipMarker {
            clip: U64(clip.0),
            marker: U64(12),
            source_time: I64(Time::from_millis(800).ticks()),
            label: "new child marker".into(),
        }],
        "Generated focused source marker",
    )
    .unwrap();
    assert!(added.changed);
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .markers
        .push(ClipMarker {
            id: MarkerId(12),
            source_time: Time::from_millis(800),
            label: "new child marker".into(),
        });
    assert_eq!(app.root_project(), &expected);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), original_history.1);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);

    // This explicit raw observation reproduces a saved wrapper whose extent
    // is stale; an unrelated marker edit must never normalize that ancestor.
    app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        let wrapper = &mut project.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(Time::from_millis(3000));
    });
    let stale = app.root_project().clone();
    let stale_history = history(&app);
    for operation in [
        Edit::AddClipMarker {
            clip: U64(clip.0),
            marker: U64(13),
            source_time: I64(Time::from_millis(900).ticks()),
            label: "refused add".into(),
        },
        Edit::UpdateClipMarker {
            clip: U64(clip.0),
            marker: U64(11),
            source_time: I64(Time::from_millis(200).ticks()),
            label: "refused update".into(),
        },
        Edit::RemoveClipMarker {
            clip: U64(clip.0),
            marker: U64(11),
        },
    ] {
        assert_eq!(
            edits::apply(&mut app, &[operation], "Refuse stale marker wrapper")
                .err()
                .unwrap()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(app.root_project(), &stale);
        assert_eq!(history(&app), stale_history);
    }
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range,
            app.doc.editor.path().to_vec()
        ),
        view
    );
}
