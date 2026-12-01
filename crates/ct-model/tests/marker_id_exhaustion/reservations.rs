//! Post-repair discriminator candidates; omitted reservation counters must fail
//! at the forced-revisit assertion, not an earlier original overflow.
use super::*;
use ct_model::{ClipboardContent, EditLinkId, LinkId, SyncGroupId, TrackId};

fn high_marker_clipboard() -> ClipboardContent {
    let (fixture, group) = child_marker(u64::MAX);
    let copied = fixture.project.timeline.copy_clips(&[group]);
    assert_eq!(copied.clips.len(), 1);
    let ClipSource::Group(group) = &copied.clips[0].1.source else {
        panic!("generated group")
    };
    assert_eq!(group.timeline.tracks[0].id, TrackId(1));
    assert_eq!(group.timeline.tracks[0].clips[0].id, ClipId(2));
    assert_eq!(group.timeline.markers[0].id, MarkerId(u64::MAX));
    fixture.unchanged_file();
    copied
}

fn paste_skipping_pending(
    timeline: &mut Timeline,
    copied: &ClipboardContent,
    pending: ClipId,
    at: i64,
) -> ClipId {
    let old = timeline.clone();
    let ids = timeline.paste(copied, ms(at), 0).unwrap();
    assert_eq!(ids.len(), 1);
    let wrapper = timeline.clip(ids[0]).unwrap();
    let ClipSource::Group(group) = &wrapper.source else {
        panic!("pasted group")
    };
    // MAX in the source forces remap to restart near1. With live tracks1/2,
    // pending3 is the first otherwise-free slot; checking only the later outer
    // wrapper ID would miss an omitted pending reservation.
    assert_ne!(
        group.timeline.tracks[0].id.0, pending.0,
        "forced remap revisit must skip the pending ID before any insertion"
    );
    for actual in [
        ids[0].0,
        group.timeline.tracks[0].id.0,
        group.timeline.tracks[0].clips[0].id.0,
        group.timeline.markers[0].id.0,
        group.timeline.markers[1].id.0,
    ] {
        assert_ne!(actual, pending.0);
    }
    assert_eq!(wrapper.start, ms(at));
    for clip in old.tracks.iter().flat_map(|track| &track.clips) {
        assert_eq!(timeline.clip(clip.id), Some(clip));
    }
    assert_eq!(timeline.markers, old.markers);
    timeline.validate().unwrap();
    ids[0]
}

#[test]
fn pending_low_id_survives_two_forced_destination_remap_revisits() {
    let mut timeline = Timeline::with_tracks(2);
    let pending = timeline.new_clip_id();
    assert_eq!(pending, ClipId(3));
    assert!(timeline.tracks.iter().all(|track| track.clips.is_empty()));
    let copied = high_marker_clipboard();
    let copied_before = copied.clone();
    let first = paste_skipping_pending(&mut timeline, &copied, pending, 4000);
    let first_clip = timeline.clip(first).unwrap().clone();
    let second = paste_skipping_pending(&mut timeline, &copied, pending, 6000);
    assert_ne!(first, second);
    assert_eq!(timeline.clip(first), Some(&first_clip));
    let mut clip = picture(8000, [3, 4, 5, 255]);
    clip.id = pending;
    assert_eq!(timeline.insert_clip(0, clip).unwrap(), pending);
    assert_eq!(copied, copied_before);
    let mut project = Project::default();
    project.timeline = timeline;
    identity_and_roundtrip(&project);
}

#[test]
fn cloned_owner_retains_pending_low_id_during_forced_remap_revisit() {
    let mut original = Timeline::with_tracks(2);
    let pending = original.new_clip_id();
    assert_eq!(pending, ClipId(3));
    let before = original.clone();
    let copied = high_marker_clipboard();
    let mut cloned = original.clone();
    paste_skipping_pending(&mut cloned, &copied, pending, 4000);
    paste_skipping_pending(&mut cloned, &copied, pending, 6000);
    assert_eq!(original, before);
    // Both owners retain the already-returned authority; no new IDs from two
    // independent clones are claimed to be globally unique.
    paste_skipping_pending(&mut original, &copied, pending, 4000);
    let mut project = Project::default();
    project.timeline = cloned;
    identity_and_roundtrip(&project);
}

#[test]
fn reserve_only_apply_commits_cursor_and_history_retains_pending_authority() {
    let fixture = Loaded::new(Project::default(), Counter::Preserve);
    let before = &fixture.project;
    assert_eq!(before.timeline.tracks.len(), 2);
    let mut editor = Editor::new(before.clone());
    let pending = editor
        .apply("Reserve pending identity only", |project| {
            Ok::<_, ()>(project.timeline.new_clip_id())
        })
        .unwrap();
    assert_eq!(pending, ClipId(3));
    assert_eq!(editor.revision(), 1);
    assert_eq!(editor.project().timeline.tracks, before.timeline.tracks);
    assert_eq!(editor.project().timeline.markers, before.timeline.markers);
    let mut expected: serde_json::Value =
        serde_json::from_str(&before.to_json(None).unwrap()).unwrap();
    expected["timeline"]["next_id"] = 3_u64.into();
    let actual: serde_json::Value =
        serde_json::from_str(&editor.project().to_json(None).unwrap()).unwrap();
    assert_eq!(
        actual, expected,
        "reserve-only success persists only the cursor"
    );
    one_undo(&mut editor, before);
    // Redo restores the reservation's captured owner state. This does not claim
    // arbitrary pending handles survive a discarded branch or disk reload.
    let reserved = editor.project().clone();
    let copied = high_marker_clipboard();
    let copied_before = copied.clone();
    editor
        .apply("Paste after reserve-only success", |project| {
            Ok::<_, ()>(paste_skipping_pending(
                &mut project.timeline,
                &copied,
                pending,
                4000,
            ))
        })
        .unwrap();
    let pasted = editor.project().clone();
    identity_and_roundtrip(&pasted);
    assert_eq!(editor.undo_id(), Some(2));
    assert!(editor.undo());
    assert_eq!(editor.project(), &reserved);
    assert!(editor.redo());
    assert_eq!(editor.project(), &pasted);
    assert_eq!(copied, copied_before);
    fixture.unchanged_file();
}

fn scalar_nine_outputs() -> Timeline {
    let mut timeline = Timeline::with_tracks(2);
    let a = timeline.insert_clip(0, picture(0, [1, 2, 3, 255])).unwrap();
    let b = timeline.insert_clip(1, picture(0, [4, 5, 6, 255])).unwrap();
    let link = timeline.new_link_id();
    let sync = timeline.new_sync_group_id();
    for track in &mut timeline.tracks {
        track.clips[0].link = Some(link);
        track.clips[0].sync_group = Some(sync);
    }
    timeline.link_clips(&[a, b]).unwrap();
    timeline.add_marker(ms(500), "one root point");
    timeline
        .captions
        .add(Time::ZERO, ms(1000), "one cue".into());
    timeline.validate().unwrap();
    // Exactly9: two tracks, two clips, shared link/sync/edit IDs once each,
    // one root marker and one cue. No allocation-count API supplies the oracle.
    timeline
}

fn scalar_rejection_is_atomic(start: u64) {
    let mut timeline = scalar_nine_outputs();
    let before = timeline.clone();
    let bytes = serde_json::to_vec(&before).unwrap();
    let mut counter = start;
    let error = timeline.remap_ids_from(&mut counter).unwrap_err();
    assert!(matches!(error, EditError::UnsupportedGroup(_)));
    assert_eq!(
        counter, start,
        "failed preflight must not advance caller authority"
    );
    assert_eq!(timeline, before);
    assert_eq!(serde_json::to_vec(&timeline).unwrap(), bytes);
    let mut control = before.clone();
    for _ in 0..4 {
        assert_eq!(timeline.new_clip_id(), control.new_clip_id());
    }
}

#[test]
fn scalar_remap_at_max_refuses_without_partial_mutation() {
    scalar_rejection_is_atomic(u64::MAX);
}

#[test]
fn scalar_remap_one_slot_short_refuses_without_partial_mutation() {
    scalar_rejection_is_atomic(u64::MAX - 8);
}

#[test]
fn scalar_remap_exact_nine_slots_uses_the_final_id_without_overflow() {
    let mut timeline = scalar_nine_outputs();
    let before = timeline.clone();
    let mut counter = u64::MAX - 9;
    timeline.remap_ids_from(&mut counter).unwrap();
    assert_eq!(counter, u64::MAX);
    assert_eq!(timeline.tracks[0].id, TrackId(u64::MAX - 8));
    assert_eq!(timeline.tracks[1].id, TrackId(u64::MAX - 7));
    assert_eq!(timeline.tracks[0].clips[0].id, ClipId(u64::MAX - 6));
    assert_eq!(timeline.tracks[1].clips[0].id, ClipId(u64::MAX - 2));
    for track in &timeline.tracks {
        assert_eq!(track.clips[0].link, Some(LinkId(u64::MAX - 5)));
        assert_eq!(track.clips[0].sync_group, Some(SyncGroupId(u64::MAX - 4)));
        assert_eq!(track.clips[0].edit_link, Some(EditLinkId(u64::MAX - 3)));
    }
    assert_eq!(timeline.markers[0].id, MarkerId(u64::MAX - 1));
    assert_eq!(timeline.captions.cues[0].id.0, u64::MAX);
    let mut expected = before;
    for (old, actual) in expected.tracks.iter_mut().zip(&timeline.tracks) {
        old.id = actual.id;
        old.clips[0].id = actual.clips[0].id;
        old.clips[0].link = actual.clips[0].link;
        old.clips[0].sync_group = actual.clips[0].sync_group;
        old.clips[0].edit_link = actual.clips[0].edit_link;
    }
    expected.markers[0].id = MarkerId(u64::MAX - 1);
    expected.captions.cues[0].id = timeline.captions.cues[0].id;
    let mut value = serde_json::to_value(&expected).unwrap();
    value["next_id"] = u64::MAX.into();
    assert_eq!(serde_json::to_value(&timeline).unwrap(), value);
    let mut project = Project::default();
    project.timeline = timeline;
    identity_and_roundtrip(&project);
}
