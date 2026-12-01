use super::*;
use ct_model::{ClipSource, Editor, Project, SyncGroupId, Time};

fn fixture_clip_mut(
    timeline: &mut ct_model::Timeline,
    id: ct_model::ClipId,
) -> Option<&mut ct_model::Clip> {
    timeline
        .tracks
        .iter_mut()
        .flat_map(|track| &mut track.clips)
        .find(|clip| clip.id == id)
}

fn fixture(count: usize) -> (Timeline, Vec<ClipId>) {
    let mut timeline = Timeline::with_tracks(count);
    let mut ids = Vec::new();
    for track in 0..count {
        let mut clip = Clip::new(
            Time::from_millis(20),
            Time::from_millis(1000),
            ClipSource::Color([40, 80, 120, 255]),
            Time::ZERO,
            None,
        );
        clip.name = Some(format!("retained {track}"));
        clip.transform.position.set_at(Time(7), [2.0, 3.0], true);
        ids.push(timeline.insert_clip(track, clip).unwrap());
    }
    timeline.add_marker(Time(10), "retained timeline marker");
    timeline.captions.add(
        Time::ZERO,
        Time::from_millis(100),
        "retained caption".into(),
    );
    (timeline, ids)
}

#[test]
fn clip_links_expand_in_requested_then_timeline_order_preserve_fields_and_share_one_undo() {
    let (mut timeline, ids) = fixture(3);
    timeline.link_clips(&ids[1..]).unwrap();
    fixture_clip_mut(&mut timeline, ids[0])
        .unwrap()
        .auto_sync_disabled = true;
    let mut project = Project::default();
    project.timeline = timeline;
    let original = project.clone();
    let mut editor = Editor::new(project);
    let (linked, affected) = editor
        .apply("link existing clips", |project| {
            link(&mut project.timeline, &[U64(ids[0].0), U64(ids[1].0)])
        })
        .unwrap();
    assert_eq!(affected, ids.iter().map(|id| U64(id.0)).collect::<Vec<_>>());
    assert_ne!(linked, U64(0));
    let mut expected = original.clone();
    assert_eq!(expected.timeline.new_link_id().0, linked.0);
    for track in &mut expected.timeline.tracks {
        track.clips[0].edit_link = Some(EditLinkId(linked.0));
        track.clips[0].auto_sync_disabled = false;
    }
    assert_eq!(editor.project(), &expected);
    let history = (editor.revision(), editor.undo_id(), editor.redo_id());
    let bytes = serde_json::to_vec(editor.project()).unwrap();
    let repeated = editor
        .apply("equal link", |project| {
            link(&mut project.timeline, &[U64(ids[1].0), U64(ids[2].0)])
        })
        .unwrap();
    assert_eq!(
        repeated,
        (linked, vec![U64(ids[1].0), U64(ids[2].0), U64(ids[0].0)])
    );
    assert_eq!(serde_json::to_vec(editor.project()).unwrap(), bytes);
    assert_eq!(
        (editor.revision(), editor.undo_id(), editor.redo_id()),
        history
    );
    assert!(editor.undo());
    assert_eq!(editor.project(), &original);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &expected);
    let unlinked = editor
        .apply("unlink closure", |project| {
            unlink(&mut project.timeline, &[U64(ids[1].0)])
        })
        .unwrap();
    assert_eq!(unlinked, vec![U64(ids[1].0), U64(ids[0].0), U64(ids[2].0)]);
    for track in &mut expected.timeline.tracks {
        track.clips[0].edit_link = None;
        track.clips[0].auto_sync_disabled = true;
    }
    assert_eq!(editor.project(), &expected);
    let history = (editor.revision(), editor.undo_id(), editor.redo_id());
    editor
        .apply("equal unlink", |project| {
            unlink(&mut project.timeline, &[U64(ids[1].0)])
        })
        .unwrap();
    assert_eq!(
        (editor.revision(), editor.undo_id(), editor.redo_id()),
        history
    );
    assert_eq!(editor.project(), &expected);
}

#[test]
fn clip_link_admission_checks_all_explicit_partners_before_noop_and_caps_expansion() {
    let (mut original, ids) = fixture(3);
    original.link_clips(&ids[1..]).unwrap();
    for reason in 0..4 {
        let mut timeline = original.clone();
        match reason {
            0 => timeline.tracks[2].locked = true,
            1 => timeline.tracks[2].clips[0].sync_group = Some(SyncGroupId(90)),
            2 => timeline.tracks[2].clips[0].id = ids[1],
            3 => timeline.tracks[2].clips[0].id = ClipId(0),
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&timeline).unwrap();
        assert!(link(&mut timeline, &[U64(ids[0].0), U64(ids[1].0)]).is_err());
        assert!(link(&mut timeline, &[U64(ids[1].0), U64(ids[2].0)]).is_err());
        assert!(unlink(&mut timeline, &[U64(ids[1].0)]).is_err());
        assert_eq!(serde_json::to_vec(&timeline).unwrap(), before);
    }
    for invalid in [vec![], vec![U64(0)], vec![U64(ids[0].0), U64(ids[0].0)]] {
        let mut timeline = original.clone();
        assert!(link(&mut timeline, &invalid).is_err());
        assert!(unlink(&mut timeline, &invalid).is_err());
        assert_eq!(timeline, original);
    }
    let (mut timeline, ids) = fixture(MAX_EDIT_CLIPS + 1);
    timeline.link_clips(&ids).unwrap();
    let before = timeline.clone();
    assert!(link(&mut timeline, &[U64(ids[0].0), U64(ids[1].0)]).is_err());
    assert!(unlink(&mut timeline, &[U64(ids[0].0)]).is_err());
    assert_eq!(timeline, before);
}

#[test]
fn unlink_refuses_unrelated_sync_settling_but_true_unlinked_noop_keeps_metadata() {
    let (mut timeline, ids) = fixture(3);
    timeline.link_clips(&ids[..2]).unwrap();
    fixture_clip_mut(&mut timeline, ids[2]).unwrap().sync_group = Some(SyncGroupId(999));
    let before = timeline.clone();
    assert!(unlink(&mut timeline, &[U64(ids[0].0)]).is_err());
    assert_eq!(
        timeline, before,
        "unrelated lone sync group must never be repaired here"
    );
    for id in &ids[..2] {
        let clip = fixture_clip_mut(&mut timeline, *id).unwrap();
        clip.edit_link = None;
        clip.auto_sync_disabled = true;
    }
    let before = serde_json::to_vec(&timeline).unwrap();
    assert_eq!(
        unlink(&mut timeline, &[U64(ids[0].0)]).unwrap(),
        vec![U64(ids[0].0)]
    );
    assert_eq!(serde_json::to_vec(&timeline).unwrap(), before);
    fixture_clip_mut(&mut timeline, ids[0])
        .unwrap()
        .auto_sync_disabled = false;
    let before = serde_json::to_vec(&timeline).unwrap();
    assert!(
        unlink(&mut timeline, &[U64(ids[0].0)]).is_err(),
        "absence of an edit link alone is not a true ordinary unlink noop"
    );
    assert_eq!(serde_json::to_vec(&timeline).unwrap(), before);
}
