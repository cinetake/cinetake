//! Generated model-only fixtures; no decoder, source access or worker.
use super::*;
use ct_model::{Clip, MediaId, Speed};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn fixture() -> (Timeline, Vec<ClipId>) {
    let mut timeline = Timeline::with_tracks(3);
    let mut ids = Vec::new();
    for track in 0..3 {
        let mut clip = Clip::new(
            Time::ZERO,
            ms(2000),
            ClipSource::Media {
                media: MediaId(track as u64 + 1),
                video_stream: Some(0),
                audio_stream: Some(7),
            },
            ms(400),
            Some(ms(4000)),
        );
        clip.transform.rotation.set_at(ms(1000), 20.0, true);
        ids.push(timeline.insert_clip(track, clip).unwrap());
    }
    timeline.link_clips(&ids[..2]).unwrap();
    let group = timeline.new_sync_group_id();
    for id in &ids[1..] {
        let at = timeline.find(*id).unwrap();
        timeline.tracks[at.track].clips[at.index].sync_group = Some(group);
    }
    timeline
        .captions
        .add(ms(500), ms(1800), "Saved manual cue".into());
    (timeline, ids)
}

#[test]
fn exact_trim_matches_existing_linked_model_and_rebases_keys_without_source_override() {
    let (mut timeline, ids) = fixture();
    let before = timeline.clone();
    let mut expected = timeline.clone();
    expected.trim_start(ids[0], ms(250)).unwrap();
    expected.trim_end(ids[0], ms(1500)).unwrap();
    assert_eq!(
        trim(&mut timeline, ids[0], ClipTrimEdge::Start, ms(250)).unwrap(),
        ms(250)
    );
    assert_eq!(
        trim(&mut timeline, ids[0], ClipTrimEdge::End, ms(1500)).unwrap(),
        ms(1500)
    );
    assert_eq!(
        timeline, expected,
        "ordinary model owns all trim/caption/link behavior"
    );
    for &id in &ids {
        let clip = timeline.clip(id).unwrap();
        assert_eq!(
            (clip.start, clip.duration, clip.source_in),
            (ms(250), ms(1250), ms(650))
        );
        assert_eq!(clip.transform.rotation.keyframes[0].time, ms(750));
        assert_eq!(clip.source, before.clip(id).unwrap().source);
        assert_eq!(clip.source_len, before.clip(id).unwrap().source_len);
        assert_eq!(clip.id, id);
    }
    let same = timeline.clone();
    assert_eq!(
        trim(&mut timeline, ids[0], ClipTrimEdge::Start, ms(250)).unwrap(),
        ms(250)
    );
    assert_eq!(timeline, same, "equal edge does not normalize or retime");
}

#[test]
fn unsafe_trim_refuses_without_partial_partner_key_or_caption_changes() {
    let (baseline, ids) = fixture();
    for reason in 0..9 {
        let mut timeline = baseline.clone();
        let at = timeline.find(ids[1]).unwrap();
        let mut edge = ClipTrimEdge::Start;
        let mut time = ms(250);
        match reason {
            0 => {
                timeline.tracks[at.track].locked = true;
                time = Time::ZERO;
            }
            1 => timeline.tracks[at.track].clips[at.index].speed = Speed::from_ppm(2_000_000),
            2 => {
                edge = ClipTrimEdge::End;
                time = ms(5000);
            }
            3 => {
                timeline.tracks[at.track].clips[at.index]
                    .transform
                    .rotation
                    .keyframes[0]
                    .time = Time(i64::MIN)
            }
            4 => timeline.tracks[at.track].magnetic = true,
            5 => timeline.captions.cues[0].end = timeline.captions.cues[0].start,
            6 => {
                for track in &mut timeline.tracks {
                    for clip in &mut track.clips {
                        clip.start = ms(500);
                        clip.source_len = Some(Time(i64::MAX));
                    }
                }
            }
            7 => time = Time(-1),
            8 => {
                edge = ClipTrimEdge::End;
                time = Time(i64::MAX);
            }
            _ => unreachable!(),
        }
        let before = timeline.clone();
        assert!(
            trim(&mut timeline, ids[0], edge, time).is_err(),
            "reason {reason}"
        );
        assert_eq!(timeline, before, "refusal {reason} is entirely inert");
    }
}
