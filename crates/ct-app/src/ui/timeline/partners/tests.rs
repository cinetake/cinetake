use super::*;
use ct_model::{Clip, ClipSource, EditLinkId, LinkId, Time};

fn timeline() -> (Timeline, [ClipId; 5]) {
    let mut timeline = Timeline::with_tracks(5);
    let mut ids = Vec::new();
    for track in 0..5 {
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(4.0),
            ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        clip.link = Some(LinkId(if track < 3 { 40 } else { 41 }));
        ids.push(timeline.insert_clip(track, clip).unwrap());
    }
    (timeline, ids.try_into().unwrap())
}

fn members(timeline: &Timeline, selection: &[ClipId]) -> Vec<ClipId> {
    let partners = Partners::new(timeline, selection);
    timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| partners.contains(clip.id))
        .map(|clip| clip.id)
        .collect()
}

#[test]
fn local_transitive_closure_keeps_locked_explicit_but_not_locked_sync() {
    let (mut timeline, ids) = timeline();
    timeline.link_clips(&[ids[1], ids[3]]).unwrap();
    timeline.tracks[2].locked = true;
    timeline.tracks[3].locked = true;
    let original = timeline.clone();
    assert_eq!(members(&timeline, &[ids[0]]), [ids[0], ids[1], ids[3]]);
    // The locked bridge cannot traverse its recording edge to the other member.
    assert_eq!(members(&timeline, &[ids[2]]), []);
    assert_eq!(members(&timeline, &[ids[4]]), []);
    assert_eq!(timeline, original);
    timeline.tracks[3].locked = false;
    assert_eq!(
        members(&timeline, &[ids[0]]),
        [ids[0], ids[1], ids[3], ids[4]]
    );
}

#[test]
fn unknown_empty_orphan_and_unrelated_selection_never_invents_relationships() {
    let (mut timeline, ids) = timeline();
    assert!(members(&timeline, &[]).is_empty());
    assert!(members(&timeline, &[ClipId(u64::MAX)]).is_empty());
    for track in &mut timeline.tracks {
        track.clips[0].sync_group = None;
    }
    // Raw recording links and a singleton explicit ID alone are not a relation.
    timeline.tracks[0].clips[0].edit_link = Some(EditLinkId(999));
    assert!(members(&timeline, &[ids[0], ids[3]]).is_empty());
    timeline.link_clips(&[ids[0], ids[1]]).unwrap();
    assert_eq!(
        members(&timeline, &[ids[0], ids[3], ClipId(u64::MAX)]),
        [ids[0], ids[1]]
    );
}

#[test]
fn same_ids_in_another_owner_and_unlink_are_recomputed() {
    let (mut timeline, ids) = timeline();
    assert_eq!(members(&timeline, &[ids[0]]), ids[..3]);
    let mut other = timeline.clone();
    other.unlink_clips(&[ids[0]]).unwrap();
    assert!(members(&other, &[ids[0]]).is_empty());
    assert_eq!(members(&timeline, &[ids[0]]), ids[..3]);
    timeline.unlink_clips(&ids[..3]).unwrap();
    assert!(members(&timeline, &[ids[0]]).is_empty());
}

#[test]
fn outline_work_is_limited_to_visible_segments_and_narrow_clips_stay_visible() {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let ctx = ui.ctx();
        let clip = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0));
        let painter = ctx
            .layer_painter(egui::LayerId::background())
            .with_clip_rect(clip);
        outline(
            &painter,
            Rect::from_min_max(pos2(-1_000_000.0, 20.0), pos2(1_000_000.0, 70.0)),
            false,
        );
    });
    output.textures_delta.clear();
    assert!(output.shapes.len() >= 10 && output.shapes.len() <= 30);
    for shape in output.shapes {
        assert!(
            shape.shape.visual_bounding_rect().width() <= 10.0,
            "offscreen dash allocation"
        );
    }
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let ctx = ui.ctx();
        outline(
            &ctx.layer_painter(egui::LayerId::background()),
            Rect::from_min_max(pos2(10.0, 10.0), pos2(12.0, 70.0)),
            false,
        );
    });
    output.textures_delta.clear();
    assert_eq!(
        output.shapes.len(),
        1,
        "two-point clip retains a relationship stroke"
    );
}
