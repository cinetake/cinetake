//! Metadata-only checks; Root owns the connected MCP/history/render route.
use super::*;
use ct_model::matte::{Matte, MatteMode, MatteSource};
use ct_model::{Clip, ClipSource, Time, audio::Ducking, camera::CompositionCamera};

fn fixture() -> Timeline {
    let mut timeline = Timeline::with_tracks(5);
    let matte_source = timeline.tracks[4].id;
    for index in 0..5 {
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([20 + index as u8, 40, 60, 255]),
            Time::ZERO,
            None,
        );
        clip.effects.matte = Some(Matte {
            source: MatteSource::Track(matte_source),
            mode: MatteMode::Luma,
        });
        timeline.insert_clip(index, clip).unwrap();
        let row = &mut timeline.tracks[index];
        row.name = Some(format!("Saved track {index}"));
        row.height = Some(64 + index as u16);
        row.volume = 0.5 + index as f32 * 0.1;
        row.hidden = index == 1;
        row.muted = index == 2;
        row.camera_exempt = index == 3;
        row.magnetic = index == 4;
        row.ducking = (index == 0).then_some(Ducking::default());
    }
    timeline.captions.add(
        Time::ZERO,
        Time::from_millis(1000),
        "Saved manual caption".into(),
    );
    timeline.add_marker(Time::from_millis(500), "Saved marker");
    timeline.camera = Some(CompositionCamera::default());
    timeline
}

#[test]
fn relative_above_below_forward_backward_and_true_noop_preserve_every_saved_field() {
    let original = fixture();
    for (from, anchor, side, order) in [
        (0, 3, TrackSide::Above, [1, 2, 3, 0, 4]),
        (0, 3, TrackSide::Below, [1, 2, 0, 3, 4]),
        (4, 1, TrackSide::Above, [0, 1, 4, 2, 3]),
        (4, 1, TrackSide::Below, [0, 4, 1, 2, 3]),
        (2, 1, TrackSide::Above, [0, 1, 2, 3, 4]),
        (2, 3, TrackSide::Below, [0, 1, 2, 3, 4]),
    ] {
        let mut timeline = original.clone();
        let mut expected = original.clone();
        expected.tracks = order.map(|index| original.tracks[index].clone()).into();
        move_relative(
            &mut timeline,
            original.tracks[from].id,
            original.tracks[anchor].id,
            side,
        )
        .unwrap();
        assert_eq!(
            timeline, expected,
            "only the literal row permutation may change"
        );
        let mut before_allocator = original.clone();
        assert_eq!(
            timeline.new_clip_id(),
            before_allocator.new_clip_id(),
            "reordering must not allocate or consume pending identities"
        );
    }
}

#[test]
fn unknown_duplicate_self_locked_crossed_and_over64_moves_refuse_without_any_mutation() {
    let original = fixture();
    for reason in 0..8 {
        let mut timeline = original.clone();
        let (mut source, mut anchor, mut side) = (
            timeline.tracks[0].id,
            timeline.tracks[3].id,
            TrackSide::Above,
        );
        match reason {
            0 => source = TrackId(u64::MAX),
            1 => anchor = TrackId(u64::MAX),
            2 => anchor = source,
            3 => timeline.tracks[1].id = timeline.tracks[2].id,
            4 => timeline.tracks[0].locked = true,
            5 => timeline.tracks[2].locked = true,
            6 => timeline.tracks[3].locked = true,
            _ => {
                source = timeline.tracks[2].id;
                anchor = timeline.tracks[3].id;
                side = TrackSide::Below; // A true order noop still requires the anchor unlocked.
                timeline.tracks[3].locked = true;
            }
        }
        let before = timeline.clone();
        assert!(move_relative(&mut timeline, source, anchor, side).is_err());
        assert_eq!(timeline, before, "reason {reason}");
    }
    let mut boundary = Timeline::with_tracks(65);
    let source = boundary.tracks[0].id;
    let permitted_anchor = boundary.tracks[63].id;
    let forbidden_anchor = boundary.tracks[64].id;
    let original = boundary.clone();
    assert!(move_relative(&mut boundary, source, forbidden_anchor, TrackSide::Above).is_err());
    assert_eq!(boundary, original);
    move_relative(&mut boundary, source, permitted_anchor, TrackSide::Above).unwrap();
    assert_eq!(
        boundary.tracks[63].id, source,
        "exactly64inclusive tracks remain admitted"
    );
    assert_eq!(boundary.tracks[64], original.tracks[64]);
}
