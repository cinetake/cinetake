//! Findings of the second review of the saved sync groups: freezes and holds pausing a
//! sound coupled to its picture by an explicit link, and Speed of Range next to a cut
//! less than a millisecond from its edge.

use super::*;
use crate::FrameRate;

const RATE: FrameRate = FrameRate::FPS_30;

fn frames(n: i64) -> Time {
    Time(n * (crate::time::TICKS_PER_SECOND / 30))
}

/// The media time track `track` plays at `t`.
fn media_at(tl: &Timeline, track: usize, t: Time) -> Option<Time> {
    tl.tracks[track].clip_at(t).map(|clip| clip.source_time(t))
}

#[test]
fn freezing_a_screen_pauses_a_microphone_linked_back_to_it() {
    // Unlinked, the microphone left its recording; E13 Link couples it to the screen
    // again (moves, cuts and speed changes take it along), so a freeze pauses it too.
    let mut tl = Timeline::with_tracks(4);
    let link = Some(tl.new_link_id());
    let part = |media: u64, video: Option<usize>, audio: Option<usize>| Clip {
        link,
        ..Clip::new(
            Time::ZERO,
            frames(90),
            ClipSource::Media {
                media: MediaId(media),
                video_stream: video,
                audio_stream: audio,
            },
            Time::ZERO,
            Some(frames(90)),
        )
    };
    let screen = tl.insert_clip(0, part(1000, Some(0), None)).unwrap();
    let mic = tl.insert_clip(1, part(1000, None, Some(1))).unwrap();
    tl.insert_clip(2, part(1000, None, Some(2))).unwrap();
    tl.insert_clip(3, part(1100, Some(0), None)).unwrap();
    tl.unlink_clips(&[mic]).unwrap();
    let unlinked = tl.clone();
    tl.link_clips(&[screen, mic]).unwrap();
    tl.freeze_frame(frames(30), frames(15)).unwrap();
    tl.validate().unwrap();
    let right = tl.tracks[0].clips.last().unwrap().clone();
    assert_eq!((right.start, right.source_in), (frames(45), frames(30)));
    // From the end of the freeze on, the microphone plays what the screen shows.
    for t in [frames(45), frames(60), frames(104)] {
        assert_eq!(media_at(&tl, 1, t), media_at(&tl, 0, t), "{t:?}");
    }
    assert_eq!(media_at(&tl, 1, frames(40)), None, "paused");
    let sound = tl.tracks[1].clips.last().unwrap();
    assert_eq!(
        sound.edit_link, right.edit_link,
        "the right halves stay linked"
    );
    assert_ne!(sound.edit_link, tl.clip(mic).unwrap().edit_link);
    // Left unlinked, the microphone keeps playing (it left its recording).
    let mut tl = unlinked;
    tl.freeze_frame(frames(30), frames(15)).unwrap();
    assert_eq!(tl.tracks[1].clips.len(), 1);
}

#[test]
fn holding_a_last_frame_pauses_a_microphone_linked_back_to_its_screen() {
    // The microphone, unlinked, stayed 4 s long when the screen was trimmed to 2 s, and
    // was then linked back: holding the screen's last frame pauses it there.
    let mut tl = Timeline::with_tracks(3);
    let parts = record(&mut tl, 1, 0.0, None);
    tl.unlink_clips(&[parts[1]]).unwrap();
    tl.trim_end(parts[0], s(2.0)).unwrap();
    assert_eq!(spans(&tl, &parts), [(0.0, 2.0), (0.0, 4.0), (0.0, 2.0)]);
    tl.link_clips(&[parts[0], parts[1]]).unwrap();
    tl.hold_frame(parts[0], Edge::End, s(1.0), RATE).unwrap();
    tl.validate().unwrap();
    let microphone = &tl.tracks[1].clips;
    assert_eq!(spans(&tl, &[microphone[0].id]), [(0.0, 2.0)]);
    assert_eq!(
        spans(&tl, &[microphone[1].id]),
        [(3.0, 5.0)],
        "{microphone:?}"
    );
    assert_eq!(microphone[1].source_in, s(2.0));
}

#[test]
fn freezing_a_picture_pauses_its_sound_detached_under_an_explicit_link() {
    // A picture with its sound (as placed before R11) and a recording link, E13-linked to
    // a title: its detached sound joins no sync group, but keeps the link to the picture.
    let mut tl = Timeline::with_tracks(3);
    let link = Some(tl.new_link_id());
    let picture = tl
        .insert_clip(
            0,
            Clip {
                link,
                ..part(1, Some(0), Some(1), 0.0, 4.0)
            },
        )
        .unwrap();
    let title = Clip::new(s(0.0), s(4.0), ClipSource::Color([0; 4]), Time::ZERO, None);
    let title = tl.insert_clip(2, title).unwrap();
    tl.link_clips(&[picture, title]).unwrap();
    let sound = tl.detach_audio(picture).unwrap();
    let detached = tl.clip(sound).unwrap();
    assert!(detached.link.is_some() && detached.sync_group.is_none());
    assert_eq!(detached.edit_link, tl.clip(picture).unwrap().edit_link);
    let track = tl.find(sound).unwrap().track;
    tl.freeze_frame(s(1.0), s(1.0)).unwrap();
    tl.validate().unwrap();
    for t in [s(2.0), s(3.0), s(4.5)] {
        assert_eq!(media_at(&tl, track, t), media_at(&tl, 0, t), "{t:?}");
    }
    assert_eq!(media_at(&tl, track, s(1.5)), None, "paused");
}

#[test]
fn a_range_starting_less_than_a_millisecond_before_a_cut_keeps_the_media_next_to_it() {
    // The 0.5 ms of each left half in the range last 4 ms slowed down to 1/8: they stay
    // clips. Twice as fast they would last 0.25 ms, so the right halves take them. Either
    // way every part plays on without a gap and without losing media.
    for factor in [0.125, 2.0] {
        let mut tl = Timeline::with_tracks(3);
        let parts = record(&mut tl, 1, 0.0, None);
        tl.split(&[parts[0]], s(2.0)).unwrap();
        tl.speed_range(s(1.9995), s(3.0), Speed::from_factor(factor), None, None)
            .unwrap();
        tl.validate().unwrap();
        for (track, lane) in tl.tracks[..3].iter().enumerate() {
            let clips = &lane.clips;
            let what = format!("{factor}× track {track}");
            for pair in clips.windows(2) {
                assert_eq!(pair[0].end(), pair[1].start, "{what}: {clips:?}");
                let jump = pair[1].source_in - pair[0].source_out();
                assert!(jump.abs() <= Time(2), "{what}: {jump:?}");
            }
            assert_eq!(clips[0].source_in, Time::ZERO, "{what}");
            assert_eq!(clips.last().unwrap().source_out(), s(4.0), "{what}");
            assert!(lane.clip_at(s(2.0)).is_some(), "{what}");
        }
        // The parts keep one clock, piece by piece.
        for index in 0..tl.tracks[0].clips.len() {
            let pieces: Vec<ClipId> = (0..3).map(|t| tl.tracks[t].clips[index].id).collect();
            assert!(
                in_sync(&tl, &pieces),
                "{factor}×: {:?}",
                spans(&tl, &pieces)
            );
        }
    }
}
