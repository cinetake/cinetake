//! Behavioral clock checks, independent of the hold/freeze eligibility predicate.
//!
//! Tracks are deliberately unlocked and nonmagnetic: the documented independent
//! locked-picture and continuous magnetic-sound exceptions have dedicated tests.

use super::*;
use crate::FrameRate;

const RATE: FrameRate = FrameRate::FPS_30;

#[derive(Clone, Copy, Debug)]
enum Operation {
    First,
    Last,
    FreezeInside,
    FreezeAfterCamera,
}

const OPERATIONS: [Operation; 4] = [
    Operation::First,
    Operation::Last,
    Operation::FreezeInside,
    Operation::FreezeAfterCamera,
];

#[derive(Clone, Copy, Debug)]
struct Case {
    speed: Speed,
    camera_duration: Time,
    sound_tail: Time,
    unknown_screen_length: bool,
    reattached_sound: bool,
    operation: Operation,
}

fn fixture(case: Case) -> (Timeline, [ClipId; 3]) {
    let mut timeline = Timeline::with_tracks(3);
    let link = Some(timeline.new_link_id());
    let definitions = [
        (Some(0), None, s(4.0)),
        (None, Some(1), case.camera_duration + case.sound_tail),
        (Some(2), None, case.camera_duration),
    ];
    let mut ids = Vec::new();
    for (track, (video_stream, audio_stream, duration)) in definitions.into_iter().enumerate() {
        let mut clip = Clip::new(
            s(0.125),
            duration,
            ClipSource::Media {
                media: MediaId(1),
                video_stream,
                audio_stream,
            },
            s(0.375) + Time(7),
            Some(s(100.0)),
        );
        clip.speed = case.speed;
        clip.link = link;
        ids.push(timeline.insert_clip(track, clip).unwrap());
    }
    let ids: [ClipId; 3] = ids.try_into().unwrap();
    let group = timeline.clip(ids[0]).unwrap().sync_group;
    assert!(group.is_some());
    assert!(
        ids.iter()
            .all(|id| timeline.clip(*id).unwrap().sync_group == group)
    );
    if case.unknown_screen_length {
        timeline.tracks[0].clips[0].source_len = None;
    }
    if case.reattached_sound {
        timeline.unlink_clips(&[ids[1]]).unwrap();
        timeline.link_clips(&[ids[1], ids[2]]).unwrap();
        assert!(timeline.clip(ids[1]).unwrap().sync_group.is_none());
        assert_eq!(
            timeline.clip(ids[0]).unwrap().sync_group,
            timeline.clip(ids[2]).unwrap().sync_group
        );
    }
    timeline.validate().unwrap();
    (timeline, ids)
}

fn close(a: Time, b: Time) -> bool {
    // Splitting an integer-floor rational clock can introduce one tick at its seam.
    (a.ticks() - b.ticks()).abs() <= 1
}

fn check_playback(before: &Timeline, after: &Timeline, length: Time, case: Case) {
    let independent_sound_after =
        if case.reattached_sound && matches!(case.operation, Operation::FreezeAfterCamera) {
            // Unlink removed the microphone from the saved group. Its explicit partner
            // is the ended camera, so freezing the screen cannot pause that microphone.
            // Check that stronger independent behavior, rather than omitting the case.
            assert_eq!(
                after.tracks[1], before.tracks[1],
                "{case:?}: independent sound changed"
            );
            Some(before.tracks[2].clips[0].end() + MIN_CLIP_DURATION)
        } else {
            None
        };
    let mut boundaries = vec![Time::ZERO];
    for timeline in [before, after] {
        for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
            boundaries.extend([clip.start, clip.end()]);
        }
    }
    boundaries.sort_unstable();
    boundaries.dedup();
    // Every topology interval, including very short resumed audio tails, is probed
    // at its first tick, midpoint and final tick. No edit implementation is queried.
    for interval in boundaries.windows(2) {
        let [from, to] = [interval[0], interval[1]];
        let middle = from + Time((to - from).ticks() / 2);
        for at in [from, middle, to - Time(1)] {
            let sound = after.tracks[1].clip_at(at);
            for track in [0, 2] {
                let Some(picture) = after.tracks[track].clip_at(at) else {
                    continue;
                };
                if picture.is_still() {
                    continue;
                }
                let shown = picture.source_time(at);
                let original = &before.tracks[track].clips[0];
                assert!(
                    close(shown, original.source_time(at))
                        || close(shown, original.source_time(at - length)),
                    "{case:?}: picture {track} at {at:?} left its original/delayed clock"
                );
                if let Some(sound) = sound {
                    if !(track == 0 && independent_sound_after.is_some_and(|from| at >= from)) {
                        assert!(
                            close(shown, sound.source_time(at)),
                            "{case:?}: picture {track} at {at:?} shows {shown:?}, sound plays {:?}",
                            sound.source_time(at)
                        );
                    }
                } else {
                    // An ended recording sound is allowed to stay ended. Silence
                    // followed by resumed sound must not run under a moving picture.
                    let resumes = after.tracks[1].clips.iter().any(|clip| clip.start > at);
                    assert!(
                        !resumes,
                        "{case:?}: moving picture {track} at {at:?} over a sound gap"
                    );
                }
            }
            if let Some(sound) = sound {
                let original = &before.tracks[1].clips[0];
                assert!(
                    close(sound.source_time(at), original.source_time(at))
                        || close(sound.source_time(at), original.source_time(at - length)),
                    "{case:?}: sound at {at:?} left its original/delayed clock"
                );
            }
        }
    }
    let original_span = before.tracks[1].clips[0].source_span();
    let played = after.tracks[1]
        .clips
        .iter()
        .fold(Time::ZERO, |sum, clip| sum + clip.source_span());
    let rounding = Time(1);
    assert!(
        played <= original_span + rounding,
        "{case:?}: repeated source audio"
    );
    assert!(
        original_span - played <= case.speed.source_len(MIN_CLIP_DURATION) + rounding,
        "{case:?}: audio disappeared beyond the documented subminimum cut tolerance"
    );
}

#[test]
fn freezing_after_an_ended_camera_keeps_its_reattached_sound_independent_of_the_screen() {
    let case = Case {
        speed: Speed::from_ppm(250_000),
        camera_duration: s(2.0),
        sound_tail: s(1.0),
        unknown_screen_length: false,
        reattached_sound: true,
        operation: Operation::FreezeAfterCamera,
    };
    let (mut timeline, ids) = fixture(case);
    let before = timeline.clone();
    let at = before.clip(ids[2]).unwrap().end() + MIN_CLIP_DURATION;
    let length = s(0.5);
    let stills = timeline.freeze_frame(at, length).unwrap();
    assert_eq!(stills.len(), 1, "only the screen is still active");
    assert_eq!(timeline.tracks[1], before.tracks[1]);
    assert_eq!(timeline.clip(ids[2]), before.clip(ids[2]));
    let inside = at + s(0.25);
    assert!(timeline.tracks[0].clip_at(inside).unwrap().is_still());
    assert_eq!(
        timeline.tracks[1]
            .clip_at(inside)
            .unwrap()
            .source_time(inside),
        before.tracks[1].clips[0].source_time(inside)
    );
    let resumed = at + s(0.75);
    let picture = timeline.tracks[0].clip_at(resumed).unwrap();
    let sound = timeline.tracks[1].clip_at(resumed).unwrap();
    assert!(!picture.is_still());
    assert_eq!(
        sound.source_time(resumed) - picture.source_time(resumed),
        case.speed.source_len(length)
    );
    check_playback(&before, &timeline, length, case);
    timeline.validate().unwrap();
}

#[test]
fn partial_holds_and_freezes_preserve_observable_recording_clocks_or_change_nothing() {
    let mut accepted = [0; OPERATIONS.len()];
    let mut refused = 0;
    let mut cases = 0;
    for ppm in [250_000, 500_000, 750_000, 1_000_000, 1_500_000, 2_000_000] {
        for camera_duration in [
            s(2.0),
            s(4.0) - Time(1),
            s(4.0),
            s(4.0) + RATE.frame_duration(),
        ] {
            for sound_tail in [
                Time(-1),
                Time::ZERO,
                Time(1),
                MIN_CLIP_DURATION - Time(1),
                MIN_CLIP_DURATION,
                MIN_CLIP_DURATION + Time(1),
                s(1.0),
            ] {
                for unknown_screen_length in [false, true] {
                    // Unknown-length media may advance at normal speed, but the
                    // model cannot retime it without a known source boundary.
                    if unknown_screen_length && ppm != 1_000_000 {
                        continue;
                    }
                    for reattached_sound in [false, true] {
                        for (operation_index, operation) in OPERATIONS.into_iter().enumerate() {
                            let case = Case {
                                speed: Speed::from_ppm(ppm),
                                camera_duration,
                                sound_tail,
                                unknown_screen_length,
                                reattached_sound,
                                operation,
                            };
                            let (mut timeline, ids) = fixture(case);
                            let before = timeline.clone();
                            let camera = before.clip(ids[2]).unwrap();
                            let length = s(0.5);
                            let result = match case.operation {
                                Operation::First => {
                                    timeline.hold_frames(&[ids[2]], Edge::Start, length, RATE)
                                }
                                Operation::Last => {
                                    timeline.hold_frames(&[ids[2]], Edge::End, length, RATE)
                                }
                                Operation::FreezeInside => timeline.freeze_frame(
                                    camera.start + Time(camera.duration.ticks() / 2),
                                    length,
                                ),
                                Operation::FreezeAfterCamera => {
                                    timeline.freeze_frame(camera.end() + MIN_CLIP_DURATION, length)
                                }
                            };
                            match result {
                                Ok(_) => {
                                    accepted[operation_index] += 1;
                                    timeline.validate().unwrap();
                                    check_playback(&before, &timeline, length, case);
                                }
                                Err(_) => {
                                    refused += 1;
                                    assert_eq!(
                                        timeline, before,
                                        "{case:?}: rejected edit changed data or next_id"
                                    );
                                }
                            }
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 1568);
    assert!(refused > 0, "unsafe partial holds must be exercised");
    assert!(
        accepted.iter().all(|count| *count > 0),
        "blanket rejection is not a correction: {accepted:?}"
    );
    eprintln!("{cases} recording clock cases: accepted {accepted:?}, refused {refused}");
}
