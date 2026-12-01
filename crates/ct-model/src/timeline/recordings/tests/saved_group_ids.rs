//! Saved recording groups: the edit that changes membership decides it, and later edits
//! of other groups never change it (probes of the R11 design review).

use super::*;

fn title(start: f64, len: f64) -> Clip {
    Clip::new(
        s(start),
        s(len),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    )
}

#[test]
fn a_part_left_uncut_on_a_locked_track_never_rejoins_the_halves() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let [screen, mic, system, camera] = [parts[0], parts[1], parts[2], parts[3]];
    tl.tracks[1].locked = true;
    let rights = tl.split(&[screen], s(2.0)).unwrap();
    tl.tracks[1].locked = false;
    // The split leaves the microphone (locked, not cut with its partners) out of the
    // recording: the left halves are one group, the right halves another.
    assert_eq!(
        sorted(tl.edit_group_ids(&[screen])),
        sorted(vec![screen, system, camera])
    );
    assert_eq!(
        sorted(tl.edit_group_ids(&[rights[0]])),
        sorted(rights.clone())
    );
    assert_eq!(tl.edit_group_ids(&[mic]), [mic]);
    // Deleting the right halves touches only their group.
    tl.delete_clips(&[rights[0]]).unwrap();
    assert_eq!(
        sorted(tl.edit_group_ids(&[screen])),
        sorted(vec![screen, system, camera])
    );
    assert_eq!(tl.edit_group_ids(&[mic]), [mic]);
    assert!(tl.linked_partners(&[mic]).is_empty());
    tl.move_clips(&[screen], s(5.0), 0).unwrap();
    assert_eq!(
        spans(&tl, &[screen, mic, system, camera]),
        [(5.0, 7.0), (0.0, 4.0), (5.0, 7.0), (5.0, 7.0)]
    );
    tl.validate().unwrap();
}

#[test]
fn a_trim_of_another_group_leaves_membership_alone() {
    // The right halves moved and head-trimmed so they replay the left halves' media.
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let [screen, mic, system, camera] = [parts[0], parts[1], parts[2], parts[3]];
    tl.tracks[1].locked = true;
    let rights = tl.split(&[screen], s(2.0)).unwrap();
    tl.tracks[1].locked = false;
    tl.move_clips(&[rights[0]], s(3.0), 0).unwrap();
    assert_eq!(tl.trim_start(rights[0], s(3.0)), Ok(s(3.0)));
    assert_eq!(
        sorted(tl.edit_group_ids(&[screen])),
        sorted(vec![screen, system, camera])
    );
    assert_eq!(tl.edit_group_ids(&[mic]), [mic]);
}

#[test]
fn a_part_that_left_on_a_head_trim_does_not_rejoin_when_trimmed_back() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let camera = parts[3];
    tl.tracks[3].locked = true;
    assert_eq!(tl.trim_start(parts[0], s(1.0)), Ok(s(1.0)));
    tl.tracks[3].locked = false;
    // The trim left the locked webcam on another clock: it left the recording.
    assert_eq!(
        sorted(tl.edit_group_ids(&[parts[0]])),
        sorted(parts[..3].to_vec())
    );
    assert_eq!(tl.edit_group_ids(&[camera]), [camera]);
    // Trimmed back, the parts line up with the webcam again, but it stays out.
    assert_eq!(tl.trim_start(parts[0], s(0.0)), Ok(Time::ZERO));
    assert_eq!(
        sorted(tl.edit_group_ids(&[parts[0]])),
        sorted(parts[..3].to_vec())
    );
    assert_eq!(tl.edit_group_ids(&[camera]), [camera]);
    assert!(!tl.linked_partners(&[parts[0]]).contains(&camera));
    tl.move_clips(&[parts[0]], s(5.0), 0).unwrap();
    assert_eq!(spans(&tl, &parts[..3]), [(5.0, 9.0); 3]);
    let webcam = tl.clip(camera).unwrap();
    assert_eq!((webcam.start, webcam.end()), (Time::ZERO, s(4.0 + FRAME)));
    tl.validate().unwrap();
}

#[test]
fn a_speed_round_trip_does_not_regroup_a_locked_part() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(0.0));
    let mic = parts[1];
    tl.tracks[1].locked = true;
    let group = [vec![parts[0]], tl.linked_partners(&[parts[0]])].concat();
    tl.set_speed(&group, Speed::from_factor(2.0), None).unwrap();
    tl.tracks[1].locked = false;
    tl.set_speed(&group, Speed::NORMAL, None).unwrap();
    assert_eq!(tl.edit_group_ids(&[mic]), [mic]);
    assert!(!tl.linked_partners(&[parts[0]]).contains(&mic));
}

#[test]
fn an_edit_link_keeps_the_part_in_its_recording() {
    let mut tl = Timeline::with_tracks(5);
    let parts = record(&mut tl, 1, 0.0, Some(0.0));
    let t = tl.insert_clip(4, title(0.0, 4.0)).unwrap();
    tl.link_clips(&[parts[0], t]).unwrap();
    // The E13 link and the recording group combine (union of both couplings).
    let everything = sorted([parts.clone(), vec![t]].concat());
    assert_eq!(sorted(tl.edit_group_ids(&[parts[1]])), everything);
    assert_eq!(sorted(tl.edit_group_ids(&[parts[0]])), everything);
    let partners = tl.linked_partners(&[parts[0]]);
    for id in [parts[1], parts[2], parts[3], t] {
        assert!(partners.contains(&id), "{id:?} in {partners:?}");
    }
    assert!(tl.linked_partners(&[parts[1]]).contains(&parts[0]));
    tl.move_clips(&[parts[1]], s(1.0), 0).unwrap();
    assert_eq!(spans(&tl, &parts), [(1.0, 5.0); 4]);
    assert_eq!(spans(&tl, &[t]), [(1.0, 5.0)]);
    tl.validate().unwrap();
}

#[test]
fn the_group_check_agrees_with_the_edit_groups() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let rights = tl.split(&[parts[0]], s(2.0)).unwrap();
    let left = tl.edit_group_ids(&[parts[0]]);
    assert_eq!(left.len(), 4);
    // A part alone is still refused: its partners must be selected with it.
    assert!(tl.clone().group_clips(&[parts[0]]).is_err());
    // Exactly the left half's edit group groups, and the right halves stay one group.
    let mut grouped = tl.clone();
    let result = grouped.group_clips(&left);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        sorted(grouped.edit_group_ids(&[rights[0]])),
        sorted(rights.clone())
    );
    grouped.validate().unwrap();
}

#[test]
fn an_unlinked_part_groups_on_its_own() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(0.0));
    tl.unlink_clips(&[parts[1]]).unwrap();
    tl.move_clips(&[parts[1]], s(5.0), 0).unwrap();
    assert_eq!(tl.edit_group_ids(&[parts[1]]), [parts[1]]);
    assert!(tl.clone().group_clips(&[parts[1]]).is_ok());
    let rest = tl.edit_group_ids(&[parts[0]]);
    assert!(tl.clone().group_clips(&rest).is_ok());
}

#[test]
fn paste_keeps_the_groups_of_the_copied_parts() {
    let mut tl = Timeline::with_tracks(4);
    let parts = record(&mut tl, 1, 0.0, Some(FRAME));
    let [screen, mic, _, _] = [parts[0], parts[1], parts[2], parts[3]];
    tl.tracks[1].locked = true;
    tl.split(&[screen], s(2.0)).unwrap();
    tl.tracks[1].locked = false;
    let content = tl.copy_clips(&[screen, mic]);
    assert_eq!(content.clips.len(), 4);
    let pasted = tl.paste(&content, s(10.0), 0).unwrap();
    let copied_mic = pasted
        .iter()
        .copied()
        .find(|id| tl.clip(*id).unwrap().duration == s(4.0))
        .unwrap();
    assert_eq!(tl.edit_group_ids(&[copied_mic]), [copied_mic]);
    assert_eq!(tl.edit_group_ids(&[pasted[0]]).len(), 3);
}

#[test]
fn linked_partners_cost_grows_linearly_with_the_selection() {
    // Four times the clips, all selected, may take about four times as long, not sixteen.
    let cost = |pieces: usize| {
        let tl = long_recording(pieces);
        let all = tl.all_clip_ids();
        let last = tl.tracks[1].clips.last().unwrap().id;
        assert_eq!(tl.linked_partners(&[last]).len(), 3);
        assert!(tl.linked_partners(&all).is_empty());
        fastest(|| tl.linked_partners(&all))
    };
    let (small, large) = (cost(250), cost(1000));
    assert!(
        large < small * 10.0,
        "{large:.4} s for 4000 clips, {small:.4} s for 1000"
    );
}
