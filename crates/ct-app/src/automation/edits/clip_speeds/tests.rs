//! Bounded helper fixtures only: no files, decoder, player or source acquisition.
use super::*;
use ct_model::{Clip, MediaId, Time};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
fn media(media: u64, start: Time, duration: Time) -> Clip {
    Clip::new(
        start,
        duration,
        ClipSource::Media {
            media: MediaId(media),
            video_stream: Some(0),
            audio_stream: Some(7),
        },
        ms(1000),
        Some(ms(20_000)),
    )
}
fn clip_mut(timeline: &mut Timeline, id: ClipId) -> &mut Clip {
    let at = timeline.find(id).unwrap();
    &mut timeline.tracks[at.track].clips[at.index]
}
fn linked() -> (Timeline, Vec<ClipId>, ClipId) {
    let mut timeline = Timeline::with_tracks(3);
    let a = timeline
        .insert_clip(0, media(1, Time::ZERO, ms(4000)))
        .unwrap();
    let b = timeline
        .insert_clip(1, media(2, Time::ZERO, ms(4000)))
        .unwrap();
    let c = timeline
        .insert_clip(2, media(3, Time::ZERO, ms(4000)))
        .unwrap();
    timeline.link_clips(&[a, b]).unwrap();
    let group = timeline.new_sync_group_id();
    for id in [b, c] {
        clip_mut(&mut timeline, id).sync_group = Some(group);
    }
    let later = timeline
        .insert_clip(
            0,
            Clip::new(
                ms(4000),
                ms(1000),
                ClipSource::Color([10, 20, 30, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    timeline.set_magnetic(0, true).unwrap();
    clip_mut(&mut timeline, a)
        .transform
        .scale
        .set_at(ms(1000), 2.0, true);
    clip_mut(&mut timeline, a)
        .audio
        .volume
        .set_at(ms(2000), 0.5, true);
    timeline
        .captions
        .add(ms(500), ms(1000), "Normal caption follow".into());
    (timeline, vec![a, b, c], later)
}

#[test]
fn clip_speed_helper_matches_shared_ui_partner_model_and_magnetic_key_retiming() {
    let (mut timeline, ids, later) = linked();
    let before = timeline.clone();
    let rate = FrameRate::new(25, 1);
    let group = crate::ui::speed::with_partners(&before, &[ids[0]]);
    assert_eq!(group, ids);
    let mut expected = before.clone();
    expected
        .set_speed(&group, Speed::from_ppm(500_000), Some(rate))
        .unwrap();
    assert_eq!(set(&mut timeline, ids[0], 500_000, rate).unwrap(), group);
    assert_eq!(
        timeline, expected,
        "all retiming/packing uses the existing normal UI model"
    );
    for id in &ids {
        assert_eq!(timeline.clip(*id).unwrap().duration, ms(8000));
        assert_eq!(
            timeline.clip(*id).unwrap().source,
            before.clip(*id).unwrap().source
        );
        assert_eq!(timeline.clip(*id).unwrap().source_in, ms(1000));
    }
    assert_eq!(timeline.clip(later).unwrap().start, ms(8000));
    assert!(
        !group.contains(&later),
        "returned IDs are speed targets, not the magnetic touched diff"
    );
    assert_eq!(
        timeline.clip(ids[0]).unwrap().transform.scale.keyframes[0].time,
        ms(2000)
    );
    assert_eq!(
        timeline.clip(ids[0]).unwrap().audio.volume.keyframes[0].time,
        ms(4000)
    );
}

#[test]
fn clip_speed_helper_noop_stays_exact_but_locked_or_unsupported_partners_never_filter() {
    let (mut timeline, ids, _) = linked();
    let before = timeline.clone();
    assert_eq!(
        set(&mut timeline, ids[0], 1_000_000, FrameRate::new(25, 1)).unwrap(),
        ids
    );
    assert_eq!(
        timeline, before,
        "an equal admitted speed never quantizes keys, captions or durations"
    );
    timeline.tracks[2].locked = true;
    let locked = timeline.clone();
    for ppm in [1_000_000, 2_000_000] {
        assert_eq!(
            set(&mut timeline, ids[0], ppm, FrameRate::new(25, 1)),
            Err(EditError::Locked)
        );
        assert_eq!(
            timeline, locked,
            "saved-sync locks are discovered even where the UI convenience helper filters them"
        );
    }
    for kind in 0..4 {
        let (mut timeline, ids, _) = linked();
        let clip = clip_mut(&mut timeline, ids[1]);
        match kind {
            0 => clip.source = ClipSource::Color([0, 0, 0, 255]),
            1 => {
                clip.source =
                    ClipSource::Group(Box::new(ct_model::Group::new(Timeline::with_tracks(1))))
            }
            2 => clip.speed = Speed::STILL,
            _ => clip.source_len = None,
        }
        let before = timeline.clone();
        assert!(
            set(&mut timeline, ids[0], 1_000_000, FrameRate::new(25, 1)).is_err(),
            "kind{kind}"
        );
        assert_eq!(timeline, before);
    }
}

#[test]
fn clip_speed_helper_refuses_raw_ppm_ambiguity_limit_unrepresentable_and_partial_model_changes() {
    let (base, ids, _) = linked();
    for ppm in [0, 99_999, 10_000_001, u64::from(u32::MAX) + 1, u64::MAX] {
        let mut timeline = base.clone();
        assert_eq!(
            set(&mut timeline, ids[0], ppm, FrameRate::new(25, 1)),
            Err(EditError::SpeedOutOfRange)
        );
        assert_eq!(timeline, base);
    }
    let mut timeline = base.clone();
    assert_eq!(
        set(
            &mut timeline,
            ClipId(u64::MAX),
            2_000_000,
            FrameRate::new(25, 1)
        ),
        Err(EditError::NotFound)
    );
    assert_eq!(timeline, base);
    let mut timeline = base.clone();
    let duplicate = timeline.clip(ids[0]).unwrap().clone();
    timeline.tracks[2].clips.push(duplicate);
    let before = timeline.clone();
    assert_eq!(
        set(&mut timeline, ids[0], 2_000_000, FrameRate::new(25, 1)),
        Err(EditError::InvalidTime)
    );
    assert_eq!(timeline, before);
    let mut timeline = base.clone();
    clip_mut(&mut timeline, ids[0]).start = Time::MAX;
    let before = timeline.clone();
    assert_eq!(
        set(&mut timeline, ids[0], 2_000_000, FrameRate::new(25, 1)),
        Err(EditError::InvalidTime)
    );
    assert_eq!(timeline, before);
    let mut timeline = Timeline::with_tracks(MAX_EDIT_CLIPS + 1);
    let mut many = Vec::new();
    for index in 0..=MAX_EDIT_CLIPS {
        many.push(
            timeline
                .insert_clip(index, media(index as u64 + 1, Time::ZERO, ms(2000)))
                .unwrap(),
        );
    }
    timeline.link_clips(&many).unwrap();
    let before = timeline.clone();
    assert!(set(&mut timeline, many[0], 2_000_000, FrameRate::new(25, 1)).is_err());
    assert_eq!(timeline, before);
    // The old model may skip a member with no room at the desired speed. This
    // explicit all-member command must refuse without publishing a partial copy.
    let mut timeline = Timeline::with_tracks(2);
    let a = timeline
        .insert_clip(0, media(1, Time::ZERO, ms(4000)))
        .unwrap();
    let b = timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                ms(1),
                ClipSource::Media {
                    media: MediaId(2),
                    video_stream: None,
                    audio_stream: Some(7),
                },
                Time::ZERO,
                Some(ms(1)),
            ),
        )
        .unwrap();
    timeline.link_clips(&[a, b]).unwrap();
    let before = timeline.clone();
    assert!(set(&mut timeline, a, 10_000_000, FrameRate::new(25, 1)).is_err());
    assert_eq!(timeline, before);
}
