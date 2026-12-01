//! Generated model metadata only; Root owns actual MCP/visual/Undo acceptance.
use super::*;
use ct_model::{MediaId, Speed, captions::CaptionFade};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn fixture() -> (Timeline, Vec<ClipId>) {
    let mut timeline = Timeline::with_tracks(3);
    let a = timeline
        .insert_clip(
            0,
            Clip::new(
                ms(1000),
                ms(2000),
                ClipSource::Color([40, 80, 160, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let b = timeline
        .insert_clip(
            1,
            Clip::new(
                ms(1500),
                ms(1000),
                ClipSource::Media {
                    media: MediaId(7),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                ms(100),
                Some(ms(4000)),
            ),
        )
        .unwrap();
    timeline.link_clips(&[a, b]).unwrap();
    timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                ms(500),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    timeline
        .captions
        .add(ms(1700), ms(2200), "Inner static caption".into());
    timeline
        .captions
        .add(ms(100), ms(600), "Outside static caption".into());
    timeline.add_marker(ms(1800), "Root marker remains root");
    (timeline, vec![a, b])
}

#[test]
fn explicit_full_closure_group_and_neutral_ungroup_match_the_model_and_keep_pending_ids() {
    let (mut timeline, ids) = fixture();
    let pending = timeline.new_clip_id();
    let original = timeline.clone();
    let mut ordinary = original.clone();
    let expected_group = ordinary.group_clips(&ids).unwrap();
    let group_id = group(
        &mut timeline,
        &ids.iter().map(|id| U64(id.0)).collect::<Vec<_>>(),
    )
    .unwrap();
    assert_eq!(group_id, expected_group);
    assert_ne!(group_id, pending);
    assert_eq!(
        timeline, ordinary,
        "the existing model owns all layer/caption/boundary behavior"
    );
    let wrapper = timeline.clip(group_id).unwrap();
    assert_eq!(
        (
            wrapper.start,
            wrapper.duration,
            wrapper.source_in,
            wrapper.source_len
        ),
        (ms(1000), ms(2000), Time::ZERO, Some(ms(2000)))
    );
    let ClipSource::Group(child) = &wrapper.source else {
        panic!("ordinary group wrapper");
    };
    assert_eq!(child.timeline.captions.cues.len(), 1);
    assert_eq!(timeline.captions.cues.len(), 1);
    assert_eq!(timeline.markers, original.markers);
    let expected_created = ordinary.ungroup_clip(group_id).unwrap();
    let created = ungroup(&mut timeline, group_id).unwrap();
    assert_eq!(created, expected_created);
    assert_eq!(created.len(), 2);
    assert!(
        created
            .iter()
            .all(|id| !ids.contains(id) && *id != pending && *id != group_id),
        "the model remaps occupied and pending structural identities"
    );
    assert_eq!(timeline, ordinary);
    assert_eq!(timeline.markers, original.markers);
    let cues = |lane: &Timeline| {
        lane.captions
            .cues
            .iter()
            .map(|cue| (cue.start, cue.end, cue.text.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        cues(&timeline),
        cues(&original),
        "static caption clocks/text survive the model round trip"
    );
}

#[test]
fn incomplete_locked_interleaved_unsafe_or_nonneutral_operations_refuse_atomically() {
    let (baseline, ids) = fixture();
    let requested: Vec<_> = ids.iter().map(|id| U64(id.0)).collect();
    for reason in 0..8 {
        let mut timeline = baseline.clone();
        let mut input = requested.clone();
        match reason {
            0 => input.truncate(1),
            1 => timeline.tracks[1].locked = true,
            2 => input.push(input[0]),
            3 => input[0] = U64(u64::MAX),
            4 => {
                timeline.add_track(1);
                timeline
                    .insert_clip(
                        1,
                        Clip::new(
                            ms(1800),
                            ms(100),
                            ClipSource::Color([9, 8, 7, 255]),
                            Time::ZERO,
                            None,
                        ),
                    )
                    .unwrap();
            }
            5 => timeline.tracks[0].clips[0].start = Time::MAX,
            6 => timeline.captions.cues[0].fade = Some(CaptionFade::preset(ms(500))),
            _ => timeline.captions.cues[0].start = Time(i64::MIN),
        }
        let before = timeline.clone();
        assert!(
            group(&mut timeline, &input).is_err(),
            "group reason {reason}"
        );
        assert_eq!(timeline, before);
        let mut expected_allocator = before.clone();
        assert_eq!(timeline.new_clip_id(), expected_allocator.new_clip_id());
    }
    let mut grouped = baseline.clone();
    let group_id = group(&mut grouped, &requested).unwrap();
    for reason in 0..6 {
        let mut timeline = grouped.clone();
        let at = timeline.find(group_id).unwrap();
        match reason {
            0 => timeline.tracks[at.track].locked = true,
            1 => timeline.tracks[at.track].volume = 0.5,
            2 => timeline.tracks[at.track].clips[at.index].speed = Speed::from_ppm(2_000_000),
            3 => timeline.tracks[at.track].clips[at.index].source_in = ms(1),
            4 => {
                let ClipSource::Group(child) =
                    &mut timeline.tracks[at.track].clips[at.index].source
                else {
                    unreachable!()
                };
                child.timeline.tracks[0].locked = true;
            }
            _ => {
                timeline.tracks[at.track].clips[at.index]
                    .transform
                    .scale
                    .value = 0.5
            }
        }
        let before = timeline.clone();
        assert!(
            ungroup(&mut timeline, group_id).is_err(),
            "ungroup reason {reason}"
        );
        assert_eq!(timeline, before);
        let mut expected_allocator = before.clone();
        assert_eq!(timeline.new_clip_id(), expected_allocator.new_clip_id());
    }
}
