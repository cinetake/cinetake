//! Registered command acceptance with generated models; no playback or GPU.
use crate::{
    EditorApp,
    document::Document,
    palette_commands::{self, Command},
};
use ct_model::{
    Clip, ClipMarker, ClipSource, Group, Marker, MarkerAddress, MarkerId, Project, Time, Timeline,
};
use egui::Context;
use std::collections::BTreeSet;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn point(id: u64, time: i64, label: &str) -> Marker {
    Marker {
        id: MarkerId(id),
        time: ms(time),
        label: label.into(),
    }
}

fn color(start: i64) -> Clip {
    Clip::new(
        ms(start),
        ms(1000),
        ClipSource::Color([31, 63, 127, 255]),
        Time::ZERO,
        None,
    )
}

fn command(id: &str) -> Command {
    let mut found = palette_commands::all()
        .into_iter()
        .filter(|command| command.stable_id() == id);
    let result = found
        .next()
        .unwrap_or_else(|| panic!("missing command {id}"));
    assert!(found.next().is_none(), "duplicate command {id}");
    result
}

struct Fixture {
    ctx: Context,
    app: EditorApp,
    before: Project,
    source_json: String,
}

impl Fixture {
    fn new(project: Project, counter: Option<u64>) -> Self {
        project.timeline.validate().unwrap();
        let mut value: serde_json::Value =
            serde_json::from_str(&project.to_json(None).unwrap()).unwrap();
        if let Some(counter) = counter {
            value["timeline"]["next_id"] = counter.into();
        }
        let source_json = serde_json::to_string_pretty(&value).unwrap();
        let before = Project::from_json(&source_json, None).unwrap();
        assert_eq!(
            serde_json::to_value(&before).unwrap()["timeline"],
            value["timeline"]
        );
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(before.clone(), None);
        Self {
            ctx,
            app,
            before,
            source_json,
        }
    }

    fn execute(&mut self, id: &str) {
        let operation = command(id);
        assert!(operation.enabled(&self.app), "disabled command {id}");
        operation.execute(&mut self.app, &self.ctx);
    }

    fn history(&mut self, before: &Project, after: &Project, prior: Option<u64>, next: u64) {
        assert_eq!(self.app.doc.editor.undo_id(), Some(next));
        self.execute("action.action-undo");
        assert_eq!(self.app.root_project(), before);
        assert_eq!(self.app.doc.editor.undo_id(), prior);
        self.execute("action.action-redo");
        assert_eq!(self.app.root_project(), after);
        assert_eq!(self.app.doc.editor.undo_id(), Some(next));
        assert!(!self.app.doc.editor.can_redo());
        after.timeline.validate().unwrap();
        assert_eq!(
            Project::from_json(&after.to_json(None).unwrap(), None).unwrap(),
            *after
        );
        assert_eq!(
            Project::from_json(&self.source_json, None).unwrap(),
            self.before
        );
    }
}

fn same_except_counter(actual: &Project, expected: &Project) {
    let actual = serde_json::to_value(actual).unwrap();
    let mut expected = serde_json::to_value(expected).unwrap();
    // The private allocation cursor may wrap. All persisted content other than
    // that explicitly allowed root cursor still compares exactly.
    expected["timeline"]["next_id"] = actual["timeline"]["next_id"].clone();
    assert_eq!(actual, expected);
}

#[test]
fn actual_root_marker_add_after_loaded_max_retains_old_addresses_and_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut project = Project::default();
    project.timeline.markers = vec![
        point(u64::MAX, 100, "maximum"),
        point(0, 200, "zero"),
        point(1, 300, "one"),
    ];
    let mut fixture = Fixture::new(project, Some(u64::MAX));
    let before = fixture.before.clone();
    let at = ms(500) + Time(7);
    fixture.app.state.playhead = at;
    fixture.execute("action.action-add-marker");
    let after = fixture.app.root_project().clone();
    assert_eq!(after.timeline.markers.len(), 4);
    assert_eq!(&after.timeline.markers[..3], &before.timeline.markers);
    let added = &after.timeline.markers[3];
    assert!(![0, 1, u64::MAX].contains(&added.id.0));
    assert_eq!((added.time, added.label.as_str()), (at, ""));
    assert_eq!(fixture.app.state.playhead, at);
    // The existing root Add action does not open/select the marker editor.
    assert!(fixture.app.state.markers.selected.is_none());
    assert!(!fixture.app.state.markers.open);
    let mut expected = before.clone();
    expected.timeline.markers.push(added.clone());
    same_except_counter(&after, &expected);
    let address = MarkerAddress {
        path: vec![],
        clip: None,
        id: added.id,
    };
    assert_eq!(
        after
            .timeline
            .resolved_markers()
            .iter()
            .filter(|p| p.address == address)
            .count(),
        1
    );
    fixture.history(&before, &after, None, 1);
}

#[test]
fn actual_clip_marker_add_after_loaded_max_selects_exact_source_address_with_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut project = Project::default();
    let mut clip = color(1000);
    clip.source_in = ms(500);
    clip.markers = vec![
        ClipMarker {
            id: MarkerId(0),
            source_time: ms(100),
            label: "trim-hidden".into(),
        },
        ClipMarker {
            id: MarkerId(u64::MAX),
            source_time: ms(750),
            label: "maximum".into(),
        },
        ClipMarker {
            id: MarkerId(1),
            source_time: ms(1100),
            label: "one".into(),
        },
    ];
    let id = project.timeline.insert_clip(0, clip).unwrap();
    let mut fixture = Fixture::new(project, None);
    let before = fixture.before.clone();
    fixture.app.state.selection = vec![id];
    let at = ms(1500) + Time(7);
    fixture.app.state.playhead = at;
    fixture.execute("action.marker-add-clip");
    let selected = fixture
        .app
        .state
        .markers
        .selected
        .clone()
        .expect("new source address selected");
    assert_eq!(selected.clip, Some(id));
    assert!(selected.path.is_empty());
    assert!(![0, 1, u64::MAX].contains(&selected.id.0));
    assert!(fixture.app.state.markers.open);
    assert_eq!(fixture.app.state.selection, [id]);
    assert_eq!(fixture.app.state.playhead, at);
    let after = fixture.app.root_project().clone();
    let actual = after.timeline.clip(id).unwrap();
    assert_eq!(actual.markers.len(), 4);
    let added = actual.markers.iter().find(|m| m.id == selected.id).unwrap();
    assert_eq!(
        (added.source_time, added.label.as_str()),
        (ms(1000) + Time(7), "")
    );
    assert_eq!(actual.marker_time(added.source_time), Some(at));
    let mut expected = before.clone();
    let location = expected.timeline.find(id).unwrap();
    expected.timeline.tracks[location.track].clips[location.index]
        .markers
        .push(added.clone());
    expected.timeline.tracks[location.track].clips[location.index]
        .markers
        .sort_by_key(|m| (m.source_time, m.id));
    assert_eq!(after, expected);
    assert_eq!(
        after
            .timeline
            .resolved_markers()
            .iter()
            .filter(|p| p.address == selected)
            .count(),
        1
    );
    fixture.history(&before, &after, None, 1);
}

fn group_source() -> ClipSource {
    let mut timeline = Timeline::with_tracks(1);
    timeline.insert_clip(0, color(0)).unwrap();
    timeline.markers = vec![
        point(u64::MAX, 250, "child maximum"),
        point(0, 750, "child zero"),
    ];
    ClipSource::Group(Box::new(Group::new(timeline)))
}

#[test]
fn actual_multi_group_paste_then_ungroup_preserve_pending_ids_source_and_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut project = Project::default();
    let a = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                group_source(),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    let b = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(1000),
                ms(1000),
                group_source(),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    project.timeline.markers = vec![point(0, 8000, "root zero"), point(1, 9000, "root one")];
    let mut fixture = Fixture::new(project, None);
    let before = fixture.before.clone();
    fixture.app.state.selection = vec![a, b];
    fixture.execute("action.action-copy");
    let clipboard = fixture.app.state.clipboard.clone().unwrap();
    assert_eq!(clipboard.clips.len(), 2);
    assert_eq!(fixture.app.root_project(), &before);
    assert_eq!(fixture.app.doc.editor.undo_id(), None);
    fixture.app.state.playhead = ms(4000);
    fixture.execute("action.action-paste");
    let pasted = fixture.app.state.selection.clone();
    assert_eq!(pasted.len(), 2);
    let after_paste = fixture.app.root_project().clone();
    let mut occupied: BTreeSet<u64> = [0, 1, 2, a.0, b.0, u64::MAX].into_iter().collect();
    for (index, id) in pasted.iter().enumerate() {
        assert!(occupied.insert(id.0), "wrapper reused an occupied identity");
        let wrapper = after_paste.timeline.clip(*id).unwrap();
        assert_eq!(
            (wrapper.start, wrapper.duration, wrapper.source_in),
            (ms(4000 + index as i64 * 1000), ms(1000), Time::ZERO)
        );
        let child = after_paste.timeline.at_path(&[*id]).unwrap();
        let old = before
            .timeline
            .at_path(&[if index == 0 { a } else { b }])
            .unwrap();
        assert_eq!(child.tracks.len(), 1);
        assert_eq!(child.tracks[0].clips.len(), 1);
        assert_eq!(child.markers.len(), 2);
        for value in [
            child.tracks[0].id.0,
            child.tracks[0].clips[0].id.0,
            child.markers[0].id.0,
            child.markers[1].id.0,
        ] {
            assert!(
                occupied.insert(value),
                "child reused an occupied or pending identity"
            );
        }
        let mut expected = old.clone();
        expected.tracks[0].id = child.tracks[0].id;
        expected.tracks[0].clips[0].id = child.tracks[0].clips[0].id;
        expected.markers[0].id = child.markers[0].id;
        expected.markers[1].id = child.markers[1].id;
        let mut expected_json = serde_json::to_value(expected).unwrap();
        let actual_json = serde_json::to_value(child).unwrap();
        expected_json["next_id"] = actual_json["next_id"].clone();
        assert_eq!(actual_json, expected_json);
    }
    assert_eq!(
        &after_paste.timeline.tracks[0].clips[..2],
        &before.timeline.tracks[0].clips
    );
    assert_eq!(after_paste.timeline.markers, before.timeline.markers);
    assert_eq!(fixture.app.state.clipboard, Some(clipboard.clone()));
    fixture.history(&before, &after_paste, None, 1);
    fixture.app.state.selection = vec![pasted[0]];
    fixture.execute("action.group-ungroup");
    let [flattened] = fixture.app.state.selection.as_slice() else {
        panic!("new child selected")
    };
    let flattened = *flattened;
    assert!(occupied.insert(flattened.0));
    let after_ungroup = fixture.app.root_project().clone();
    assert!(after_ungroup.timeline.clip(pasted[0]).is_none());
    for preserved in [a, b, pasted[1]] {
        assert_eq!(
            after_ungroup.timeline.clip(preserved),
            after_paste.timeline.clip(preserved)
        );
    }
    let mut expected_clip = color(4000);
    expected_clip.id = flattened;
    assert_eq!(after_ungroup.timeline.clip(flattened), Some(&expected_clip));
    assert_eq!(after_ungroup.timeline.markers.len(), 4);
    for (index, expected_time) in [4250, 4750].into_iter().enumerate() {
        let marker = &after_ungroup.timeline.markers[index];
        assert!(occupied.insert(marker.id.0));
        assert_eq!(marker.time, ms(expected_time));
        assert_eq!(
            marker.label,
            if index == 0 {
                "child maximum"
            } else {
                "child zero"
            }
        );
    }
    assert_eq!(
        &after_ungroup.timeline.markers[2..],
        &before.timeline.markers
    );
    assert_eq!(fixture.app.state.clipboard, Some(clipboard));
    fixture.history(&after_paste, &after_ungroup, Some(1), 2);
}
