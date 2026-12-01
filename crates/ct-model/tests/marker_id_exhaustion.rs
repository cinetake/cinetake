//! Source-only diagnostic candidate: execute unchanged production before repair.
use std::collections::BTreeSet;
use std::path::PathBuf;

use ct_model::{
    Clip, ClipId, ClipMarker, ClipSource, EditError, Editor, Group, Marker, MarkerId, Project,
    Time, Timeline,
};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

enum Counter {
    Preserve,
    Omit,
    Value(u64),
}

struct Loaded {
    project: Project,
    path: PathBuf,
    original: Vec<u8>,
    _directory: tempfile::TempDir,
}

impl Loaded {
    fn new(project: Project, counter: Counter) -> Self {
        project.timeline.validate().unwrap();
        let mut value: serde_json::Value =
            serde_json::from_str(&project.to_json(None).unwrap()).unwrap();
        let timeline = value["timeline"].as_object_mut().unwrap();
        match counter {
            Counter::Preserve => {}
            Counter::Omit => {
                timeline.remove("next_id").unwrap();
            }
            Counter::Value(id) => {
                timeline.insert("next_id".into(), id.into());
            }
        }
        let original = serde_json::to_vec_pretty(&value).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("generated.ctproj");
        std::fs::write(&path, &original).unwrap();
        // Opt-in evidence capture uses only the harness's generated input bytes.
        // The actual load path and unchanged-file oracle remain the same.
        if let Some(archive) = std::env::var_os("CT_ID_TEST_INPUTS") {
            let mut copy = tempfile::Builder::new()
                .prefix("marker-id-input-")
                .suffix(".json")
                .tempfile_in(archive)
                .unwrap();
            std::io::Write::write_all(&mut copy, &original).unwrap();
            let (_, archived) = copy.keep().unwrap();
            println!("ARCHIVED_GENERATED_MARKER_INPUT={}", archived.display());
        }
        let loaded = Project::load(&path).unwrap();
        assert_eq!(loaded.timeline.tracks, project.timeline.tracks);
        assert_eq!(loaded.timeline.markers, project.timeline.markers);
        // Omitted legacy counters get their existing serde default, not a new
        // allocator or ID rewrite. The actual source file remains byte-identical.
        value["timeline"]
            .as_object_mut()
            .unwrap()
            .entry("next_id")
            .or_insert(0_u64.into());
        let canonical: serde_json::Value =
            serde_json::from_str(&loaded.to_json(None).unwrap()).unwrap();
        assert_eq!(canonical, value);
        let fixture = Self {
            project: loaded,
            path,
            original,
            _directory: directory,
        };
        fixture.unchanged_file();
        fixture
    }

    fn unchanged_file(&self) {
        assert_eq!(std::fs::read(&self.path).unwrap(), self.original);
    }
}

fn point(id: u64, time: i64, label: &str) -> Marker {
    Marker {
        id: MarkerId(id),
        time: ms(time),
        label: label.into(),
    }
}

fn root_edges(counter: Counter) -> Loaded {
    let mut project = Project::default();
    project.timeline.markers = vec![
        point(0, 100, "zero"),
        point(1, 200, "one"),
        point(u64::MAX, 300, "maximum"),
    ];
    Loaded::new(project, counter)
}

fn identity_and_roundtrip(project: &Project) {
    fn check(timeline: &Timeline) {
        let root_ids: BTreeSet<_> = timeline.markers.iter().map(|m| m.id).collect();
        assert_eq!(root_ids.len(), timeline.markers.len());
        let track_ids: BTreeSet<_> = timeline.tracks.iter().map(|track| track.id).collect();
        assert_eq!(track_ids.len(), timeline.tracks.len());
        let mut clip_ids = BTreeSet::new();
        for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
            assert!(clip_ids.insert(clip.id));
            let ids: BTreeSet<_> = clip.markers.iter().map(|m| m.id).collect();
            assert_eq!(ids.len(), clip.markers.len());
            if let ClipSource::Group(group) = &clip.source {
                check(&group.timeline);
            }
        }
    }
    check(&project.timeline);
    project.timeline.validate().unwrap();
    let json = project.to_json(None).unwrap();
    let reloaded = Project::from_json(&json, None).unwrap();
    assert_eq!(reloaded.timeline, project.timeline);
    assert_eq!(reloaded.to_json(None).unwrap(), json);
}

fn one_undo(editor: &mut Editor, before: &Project) {
    let after = editor.project().clone();
    identity_and_roundtrip(&after);
    assert_eq!(editor.undo_id(), Some(1));
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &after);
    assert!(!editor.can_redo());
}

fn no_history(editor: &Editor, before: &Project) {
    assert_eq!(editor.project(), before);
    assert_eq!(editor.revision(), 0);
    assert_eq!(editor.undo_id(), None);
    assert!(!editor.can_undo());
    assert!(!editor.can_redo());
}

#[test]
fn loaded_root_zero_and_max_resolve_without_rewriting_legacy_file_control() {
    for counter in [Counter::Value(0), Counter::Omit] {
        let fixture = root_edges(counter);
        let editor = Editor::new(fixture.project.clone());
        let points = editor.project().timeline.resolved_markers();
        assert_eq!(points.len(), 3);
        for (point, expected) in points.iter().zip(&fixture.project.timeline.markers) {
            assert_eq!((point.time, &point.label), (expected.time, &expected.label));
            assert_eq!(point.address.id, expected.id);
            assert!(point.address.path.is_empty());
            assert_eq!(point.address.clip, None);
        }
        identity_and_roundtrip(editor.project());
        no_history(&editor, &fixture.project);
        fixture.unchanged_file();
    }
}

#[test]
fn ordinary_root_and_clip_markers_keep_existing_numbering_control() {
    let mut timeline = Timeline::with_tracks(1);
    assert_eq!(timeline.add_marker(ms(100), "first"), MarkerId(2));
    assert_eq!(timeline.add_marker(ms(200), "second"), MarkerId(3));
    let clip = timeline
        .insert_clip(0, picture(0, [10, 20, 30, 255]))
        .unwrap();
    assert_eq!(clip, ClipId(4));
    assert_eq!(
        timeline.add_clip_marker(clip, ms(250), "one").unwrap(),
        MarkerId(1)
    );
    assert_eq!(
        timeline.add_clip_marker(clip, ms(500), "two").unwrap(),
        MarkerId(2)
    );
    let mut project = Project::default();
    project.timeline = timeline;
    let fixture = Loaded::new(project, Counter::Preserve);
    identity_and_roundtrip(&fixture.project);
    fixture.unchanged_file();
}

fn add_after_root_max(counter: Counter) {
    let fixture = root_edges(counter);
    let before = &fixture.project;
    let mut editor = Editor::new(before.clone());
    let id = editor
        .apply("Add root marker after loaded maximum", |project| {
            Ok::<_, ()>(project.timeline.add_marker(ms(500), "new"))
        })
        .unwrap();
    assert!(![0, 1, u64::MAX].contains(&id.0));
    assert_eq!(
        &editor.project().timeline.markers[..3],
        &before.timeline.markers
    );
    assert_eq!(
        editor.project().timeline.markers[3],
        point(id.0, 500, "new")
    );
    one_undo(&mut editor, before);
    fixture.unchanged_file();
}

#[test]
fn root_marker_max_with_zero_counter_allocates_a_distinct_id() {
    add_after_root_max(Counter::Value(0));
}

#[test]
fn root_marker_max_with_omitted_counter_allocates_a_distinct_id() {
    add_after_root_max(Counter::Omit);
}

#[test]
fn stale_nonzero_counter_cannot_alias_or_remove_an_existing_root_marker() {
    let mut project = Project::default();
    project.timeline.markers = vec![point(3, 100, "existing")];
    let fixture = Loaded::new(project, Counter::Value(2));
    let before = &fixture.project;
    let mut editor = Editor::new(before.clone());
    let id = editor
        .apply("Add after stale counter", |project| {
            Ok::<_, ()>(project.timeline.add_marker(ms(500), "new"))
        })
        .unwrap();
    assert_ne!(
        id,
        MarkerId(3),
        "the new point must not alias the existing address"
    );
    assert_eq!(
        editor.project().timeline.markers[0],
        before.timeline.markers[0]
    );
    one_undo(&mut editor, before);
    editor
        .apply("Rename new point only", |project| {
            project.timeline.rename_marker(id, "renamed")
        })
        .unwrap();
    assert_eq!(
        editor.project().timeline.markers[0],
        before.timeline.markers[0]
    );
    assert_eq!(editor.project().timeline.markers[1].label, "renamed");
    editor
        .apply("Remove new point only", |project| {
            project.timeline.remove_marker(id)
        })
        .unwrap();
    assert_eq!(editor.project().timeline.markers, before.timeline.markers);
    fixture.unchanged_file();
}

fn picture(start: i64, rgba: [u8; 4]) -> Clip {
    Clip::new(
        ms(start),
        ms(1000),
        ClipSource::Color(rgba),
        Time::ZERO,
        None,
    )
}

fn clip_edges() -> (Loaded, ClipId) {
    let mut project = Project::default();
    let mut clip = picture(1000, [20, 40, 60, 255]);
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
            label: "visible maximum".into(),
        },
        ClipMarker {
            id: MarkerId(1),
            source_time: ms(1100),
            label: "visible one".into(),
        },
    ];
    let id = project.timeline.insert_clip(0, clip).unwrap();
    (Loaded::new(project, Counter::Preserve), id)
}

#[test]
fn clip_local_max_allows_a_new_source_point_without_discarding_hidden_metadata() {
    let (fixture, clip) = clip_edges();
    let before = &fixture.project;
    let old = before.timeline.clip(clip).unwrap();
    assert_eq!(old.marker_time(ms(100)), None);
    let mut editor = Editor::new(before.clone());
    let id = editor
        .apply("Add clip-local point after maximum", |project| {
            project.timeline.add_clip_marker(clip, ms(1500), "new")
        })
        .unwrap();
    assert!(![0, 1, u64::MAX].contains(&id.0));
    let changed = editor.project().timeline.clip(clip).unwrap();
    assert_eq!(changed.markers.len(), 4);
    for marker in &old.markers {
        assert_eq!(
            changed.markers.iter().find(|m| m.id == marker.id),
            Some(marker)
        );
    }
    let mut expected = old.clone();
    expected.markers = changed.markers.clone();
    assert_eq!(changed, &expected);
    let added = changed
        .markers
        .iter()
        .find(|marker| marker.id == id)
        .unwrap();
    assert_eq!(added.source_time, ms(1000));
    assert_eq!(added.label, "new");
    assert_eq!(changed.marker_time(added.source_time), Some(ms(1500)));
    let resolved = editor.project().timeline.resolved_markers();
    let point = resolved
        .iter()
        .find(|point| point.address.id == id)
        .unwrap();
    assert_eq!(point.address.clip, Some(clip));
    assert!(point.address.path.is_empty());
    assert_eq!(point.time, ms(1500));
    one_undo(&mut editor, before);
    fixture.unchanged_file();
}

#[test]
fn clip_local_lock_and_outside_time_fail_without_history_control() {
    let (fixture, clip) = clip_edges();
    for locked in [false, true] {
        let mut before = fixture.project.clone();
        before.timeline.tracks[0].locked = locked;
        let mut editor = Editor::new(before.clone());
        let result = editor.apply("Rejected point", |project| {
            project
                .timeline
                .add_clip_marker(clip, ms(if locked { 1500 } else { 0 }), "no")
        });
        assert_eq!(
            result,
            Err(if locked {
                EditError::Locked
            } else {
                EditError::InvalidTime
            })
        );
        no_history(&editor, &before);
    }
    fixture.unchanged_file();
}

fn child_marker(top: u64) -> (Loaded, ClipId) {
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(0, picture(0, [100, 120, 140, 255]))
        .unwrap();
    child.markers = vec![point(top, 250, "nested high"), point(0, 750, "nested zero")];
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(1000),
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    project
        .timeline
        .insert_clip(0, picture(2000, [9, 8, 7, 255]))
        .unwrap();
    project.timeline.markers = vec![point(0, 4000, "parent zero"), point(1, 5000, "parent one")];
    (Loaded::new(project, Counter::Preserve), group)
}

#[test]
fn child_max_marker_copy_is_readonly_and_keeps_nested_clock_control() {
    let (fixture, group) = child_marker(u64::MAX);
    let before = &fixture.project;
    let editor = Editor::new(before.clone());
    let copied = editor.project().timeline.copy_clips(&[group]);
    assert_eq!(copied.clips.len(), 1);
    assert_eq!(copied.duration, ms(1000));
    let mut expected = before.timeline.clip(group).unwrap().clone();
    expected.start = Time::ZERO;
    assert_eq!(copied.clips[0].1, expected);
    let points = editor.project().timeline.resolved_markers();
    assert_eq!((points[0].time, points[1].time), (ms(1250), ms(1750)));
    assert_eq!(points[0].address.path, [group]);
    assert_eq!(points[0].address.id, MarkerId(u64::MAX));
    no_history(&editor, before);
    fixture.unchanged_file();
}

fn ungroup_high_marker(top: u64) {
    let (fixture, group) = child_marker(top);
    let before = &fixture.project;
    let remaining = before.timeline.tracks[0].clips[1].clone();
    let mut editor = Editor::new(before.clone());
    let created = editor
        .apply("Ungroup high child marker", |project| {
            project.timeline.ungroup_clip(group)
        })
        .unwrap();
    assert_eq!(created.len(), 1);
    assert!(editor.project().timeline.clip(group).is_none());
    assert_eq!(
        editor.project().timeline.clip(remaining.id),
        Some(&remaining)
    );
    let child = editor.project().timeline.clip(created[0]).unwrap();
    assert_eq!(
        (child.start, child.duration, child.source_in),
        (ms(1000), ms(1000), Time::ZERO)
    );
    assert_eq!(child.source, ClipSource::Color([100, 120, 140, 255]));
    let markers = &editor.project().timeline.markers;
    assert_eq!(markers.len(), 4);
    assert_eq!(
        (markers[0].time, markers[0].label.as_str()),
        (ms(1250), "nested high")
    );
    assert_eq!(
        (markers[1].time, markers[1].label.as_str()),
        (ms(1750), "nested zero")
    );
    assert!(![0, 1].contains(&markers[0].id.0));
    assert!(![0, 1].contains(&markers[1].id.0));
    assert_ne!(markers[0].id, markers[1].id);
    assert_eq!(&markers[2..], &before.timeline.markers);
    one_undo(&mut editor, before);
    fixture.unchanged_file();
}

#[test]
fn ungroup_child_max_marker_preserves_parent_addresses_and_one_undo() {
    ungroup_high_marker(u64::MAX);
}

#[test]
fn ungroup_child_max_minus_one_marker_preserves_parent_addresses_and_one_undo() {
    ungroup_high_marker(u64::MAX - 1);
}

#[test]
fn two_pastes_of_high_child_markers_keep_caller_reservations_and_next_insert_usable() {
    let (fixture, group) = child_marker(u64::MAX - 1);
    let before = &fixture.project;
    let original_clips = before.timeline.tracks[0].clips.clone();
    let occupied: BTreeSet<_> = before
        .timeline
        .tracks
        .iter()
        .flat_map(|track| {
            std::iter::once(track.id.0).chain(track.clips.iter().map(|clip| clip.id.0))
        })
        .chain(before.timeline.markers.iter().map(|marker| marker.id.0))
        .collect();
    let copied = before.timeline.copy_clips(&[group]);
    let copied_before = copied.clone();
    let mut editor = Editor::new(before.clone());
    let ids = editor
        .apply("Paste two high-marker groups", |project| {
            let mut ids = project.timeline.paste(&copied, ms(4000), 0)?;
            ids.extend(project.timeline.paste(&copied, ms(6000), 0)?);
            Ok::<_, EditError>(ids)
        })
        .unwrap();
    assert_eq!(ids.len(), 2);
    let mut newly_used = BTreeSet::new();
    for (index, id) in ids.iter().enumerate() {
        assert!(!occupied.contains(&id.0));
        assert!(newly_used.insert(id.0));
        let wrapper = editor.project().timeline.clip(*id).unwrap();
        assert_eq!(wrapper.start, ms(if index == 0 { 4000 } else { 6000 }));
        let child = editor.project().timeline.at_path(&[*id]).unwrap();
        for id in child
            .tracks
            .iter()
            .flat_map(|track| {
                std::iter::once(track.id.0).chain(track.clips.iter().map(|clip| clip.id.0))
            })
            .chain(child.markers.iter().map(|marker| marker.id.0))
        {
            assert!(!occupied.contains(&id));
            assert!(newly_used.insert(id));
        }
        assert_eq!(child.markers.len(), 2);
        assert_eq!(
            (child.markers[0].time, child.markers[0].label.as_str()),
            (ms(250), "nested high")
        );
        assert_eq!(
            (child.markers[1].time, child.markers[1].label.as_str()),
            (ms(750), "nested zero")
        );
    }
    assert_eq!(
        &editor.project().timeline.tracks[0].clips[..2],
        &original_clips
    );
    assert_eq!(editor.project().timeline.markers, before.timeline.markers);
    assert_eq!(copied, copied_before);
    one_undo(&mut editor, before);
    let after_paste = editor.project().clone();
    let fresh = editor
        .apply("Insert after high-marker paste", |project| {
            project
                .timeline
                .insert_clip(0, picture(8000, [1, 2, 3, 255]))
        })
        .unwrap();
    assert!(!occupied.contains(&fresh.0));
    assert!(!newly_used.contains(&fresh.0));
    identity_and_roundtrip(editor.project());
    let after_insert = editor.project().clone();
    assert_eq!(editor.undo_id(), Some(2));
    assert!(editor.undo());
    assert_eq!(editor.project(), &after_paste);
    assert!(editor.redo());
    assert_eq!(editor.project(), &after_insert);
    assert_eq!(copied, copied_before);
    fixture.unchanged_file();
}

#[path = "marker_id_exhaustion/structural.rs"]
mod structural;

#[path = "marker_id_exhaustion/reservations.rs"]
mod reservations;
