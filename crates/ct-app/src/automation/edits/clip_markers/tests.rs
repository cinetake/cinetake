use super::*;
use ct_model::{ClipSource, Editor, Project};

fn fixture() -> (Project, ClipId) {
    let mut project = Project::default();
    let mut clip = Clip::new(
        Time::from_millis(20),
        Time::from_millis(100),
        ClipSource::Color([20, 80, 140, 255]),
        Time::from_millis(40),
        Some(Time::from_millis(1000)),
    );
    clip.name = Some("unchanged clip".into());
    clip.transform.position.set_at(Time(7), [2.0, 3.0], true);
    clip.markers.push(ClipMarker {
        id: MarkerId(2),
        source_time: Time(10),
        label: "retained".into(),
    });
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.add_marker(Time(8), "timeline marker");
    (project, id)
}

#[test]
fn clip_marker_explicit_identity_sort_and_equal_update_share_atomic_history() {
    let (original, clip) = fixture();
    let mut editor = Editor::new(original.clone());
    editor
        .apply("source points", |project| {
            add(
                &mut project.timeline,
                clip,
                MarkerId(6),
                Time(50),
                "  literal six  ",
            )?;
            add(&mut project.timeline, clip, MarkerId(5), Time(50), "five")?;
            update(
                &mut project.timeline,
                clip,
                MarkerId(2),
                Time(20),
                "updated",
            )
        })
        .unwrap();
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].markers = vec![
        ClipMarker {
            id: MarkerId(2),
            source_time: Time(20),
            label: "updated".into(),
        },
        ClipMarker {
            id: MarkerId(5),
            source_time: Time(50),
            label: "five".into(),
        },
        ClipMarker {
            id: MarkerId(6),
            source_time: Time(50),
            label: "  literal six  ".into(),
        },
    ];
    assert_eq!(editor.project(), &expected);
    let revision = editor.revision();
    let undo = editor.undo_id();
    editor
        .apply("equal source point", |project| {
            update(
                &mut project.timeline,
                clip,
                MarkerId(6),
                Time(50),
                "  literal six  ",
            )
        })
        .unwrap();
    assert_eq!(editor.revision(), revision);
    assert_eq!(editor.undo_id(), undo);
    assert!(
        editor
            .apply("rollback", |project| {
                remove(&mut project.timeline, clip, MarkerId(5))?;
                add(
                    &mut project.timeline,
                    clip,
                    MarkerId(6),
                    Time(99),
                    "collision",
                )
            })
            .is_err()
    );
    assert_eq!(editor.project(), &expected);
    assert_eq!(editor.undo_id(), undo);
    assert!(editor.undo());
    assert_eq!(editor.project(), &original);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &expected);
    editor
        .apply("remove source point", |project| {
            remove(&mut project.timeline, clip, MarkerId(5))
        })
        .unwrap();
    expected.timeline.tracks[0].clips[0].markers.remove(1);
    assert_eq!(editor.project(), &expected);
    let mut unsorted = original.timeline;
    unsorted.tracks[0].clips[0].markers.insert(
        0,
        ClipMarker {
            id: MarkerId(4),
            source_time: Time(80),
            label: "first raw row".into(),
        },
    );
    let before = unsorted.clone();
    update(&mut unsorted, clip, MarkerId(2), Time(10), "retained").unwrap();
    assert_eq!(
        unsorted, before,
        "equal update must not sort unrelated legacy rows"
    );
}

#[test]
fn clip_marker_guards_reject_ambiguity_locks_and_bad_new_points_but_allow_clock_cleanup() {
    let (original, id) = fixture();
    for reason in 0..6 {
        let mut timeline = original.timeline.clone();
        let mut clip = id;
        match reason {
            0 => timeline.tracks[0].locked = true,
            1 => {
                let duplicate = timeline.tracks[0].clips[0].clone();
                timeline.tracks[1].clips.push(duplicate);
            }
            2 => {
                let duplicate = timeline.tracks[0].clips[0].markers[0].clone();
                timeline.tracks[0].clips[0].markers.push(duplicate);
            }
            3 => clip = ClipId(0),
            4 => clip = ClipId(u64::MAX),
            5 => timeline.tracks[0].clips[0].source_len = Some(Time::ZERO),
            _ => unreachable!(),
        }
        let before = timeline.clone();
        assert!(add(&mut timeline, clip, MarkerId(7), Time(1), "new").is_err());
        assert!(update(&mut timeline, clip, MarkerId(2), Time(10), "retained").is_err());
        if reason != 5 {
            assert!(remove(&mut timeline, clip, MarkerId(2)).is_err());
        }
        assert_eq!(timeline, before);
    }
    for (marker, time, label) in [
        (MarkerId(0), Time(1), "zero identity".to_owned()),
        (MarkerId(7), Time(-1), "negative clock".to_owned()),
        (
            MarkerId(7),
            Time::from_millis(1000),
            "exclusive source end".to_owned(),
        ),
        (MarkerId(7), Time(1), "bad\0label".to_owned()),
        (MarkerId(7), Time(1), "x".repeat(MAX_TEXT_BYTES + 1)),
    ] {
        let mut timeline = original.timeline.clone();
        assert!(add(&mut timeline, id, marker, time, &label).is_err());
        assert_eq!(timeline, original.timeline);
    }
    let mut timeline = original.timeline.clone();
    timeline.tracks[0].clips[0].source_len = None;
    add(
        &mut timeline,
        id,
        MarkerId(7),
        Time(i64::MAX),
        "unknown length",
    )
    .unwrap();
    timeline.tracks[0].clips[0].source_len = Some(Time(-1));
    timeline.tracks[0].clips[0].markers[0].source_time = Time(-99);
    remove(&mut timeline, id, MarkerId(2)).unwrap();
    assert_eq!(timeline.tracks[0].clips[0].markers.len(), 1);
    assert_eq!(timeline.tracks[0].clips[0].markers[0].id, MarkerId(7));
}
