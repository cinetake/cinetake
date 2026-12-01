//! Target-only candidate. Execute the current production path before repairing it.
use ct_model::{
    Clip, ClipId, ClipSource, EditError, EditLinkId, Editor, LinkId, Project, SyncGroupId, Time,
    Timeline,
};

fn picture() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([31, 63, 127, 255]),
        Time::ZERO,
        None,
    )
}

fn incoming_relationship(relationship: &str) {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    let before = project.clone();
    let mut source = picture();
    match relationship {
        "recording" => source.link = Some(LinkId(2)),
        "sync" => source.sync_group = Some(SyncGroupId(2)),
        "explicit" => source.edit_link = Some(EditLinkId(2)),
        _ => unreachable!(),
    }
    let original_source = source.clone();
    let mut editor = Editor::new(project);
    let id = editor
        .apply("Insert caller-owned relationship", |project| {
            project.timeline.insert_clip(0, source.clone())
        })
        .unwrap();
    assert_ne!(id.0, 0);
    assert_ne!(id.0, 1, "the existing track retains its identity");
    assert_ne!(
        id.0, 2,
        "fresh ClipId aliases the incoming {relationship} identity before publication"
    );
    let mut expected = original_source.clone();
    expected.id = id;
    assert_eq!(editor.project().timeline.clip(id), Some(&expected));
    assert_eq!(source, original_source);
    assert_eq!(editor.project().timeline.tracks.len(), 1);
    assert_eq!(editor.project().timeline.tracks[0].id.0, 1);
    assert_eq!(editor.project().timeline.tracks[0].clips.len(), 1);
    assert!(editor.project().timeline.markers.is_empty());
    editor.project().timeline.validate().unwrap();
    let after = editor.project().clone();
    assert_eq!(editor.undo_id(), Some(1));
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &after);
    assert!(!editor.can_redo());
    // A lone sync member is intentionally removed by the existing loader.
    // Complete this generated persistence fixture only AFTER the incoming-ID,
    // exact payload, and one-Undo/Redo assertions above have all run.
    let after = if relationship == "sync" {
        let mut complete = after.clone();
        complete.timeline.add_track(1);
        let partner = complete
            .timeline
            .insert_clip(1, original_source.clone())
            .unwrap();
        assert_ne!(partner, id);
        assert_ne!(partner.0, 2);
        let mut expected_partner = original_source.clone();
        expected_partner.id = partner;
        assert_eq!(complete.timeline.clip(id), Some(&expected));
        assert_eq!(complete.timeline.clip(partner), Some(&expected_partner));
        assert_eq!(complete.timeline.tracks.len(), 2);
        assert_eq!(complete.timeline.tracks[1].clips.len(), 1);
        complete.timeline.validate().unwrap();
        complete
    } else {
        after
    };
    assert_eq!(
        Project::from_json(&after.to_json(None).unwrap(), None).unwrap(),
        after
    );
}

#[test]
fn incoming_recording_link_is_reserved_before_assigning_a_zero_clip_id() {
    incoming_relationship("recording");
}

#[test]
fn incoming_sync_group_is_reserved_before_assigning_a_zero_clip_id() {
    incoming_relationship("sync");
}

#[test]
fn incoming_explicit_edit_link_is_reserved_before_assigning_a_zero_clip_id() {
    incoming_relationship("explicit");
}

#[test]
fn incoming_explicit_clip_id_and_pending_caller_id_are_preserved_control() {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    let before = project.clone();
    let mut source = picture();
    source.id = ClipId(9);
    source.link = Some(LinkId(3));
    source.sync_group = Some(SyncGroupId(4));
    source.edit_link = Some(EditLinkId(5));
    let original_source = source.clone();
    let mut editor = Editor::new(project);
    let (pending, fresh) = editor
        .apply("Preserve explicit and pending identities", |project| {
            let pending = project.timeline.new_clip_id();
            assert_eq!(pending, ClipId(2));
            assert_eq!(project.timeline.insert_clip(0, source.clone())?, ClipId(9));
            let fresh = project.timeline.new_clip_id();
            assert!(![0, 1, 2, 3, 4, 5, 9].contains(&fresh.0));
            Ok::<_, EditError>((pending, fresh))
        })
        .unwrap();
    assert_ne!(pending, fresh);
    assert_eq!(
        editor.project().timeline.clip(ClipId(9)),
        Some(&original_source)
    );
    assert_eq!(source, original_source);
    assert_eq!(editor.project().timeline.tracks[0].clips.len(), 1);
    let after = editor.project().clone();
    assert_eq!(editor.undo_id(), Some(1));
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(editor.redo());
    assert_eq!(editor.project(), &after);
}
