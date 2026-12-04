use super::*;
use ct_model::provenance::{Provenance, ProvenanceStatus, Segment};
use ct_model::transition::{Transition, TransitionKind};
use ct_model::{
    AudioStreamInfo, Clip, Group, Keyframe, MediaInfo, MediaItem, Speed, VideoStreamInfo,
};

const RATE: FrameRate = FrameRate::FPS_30;
const PICTURE: MediaId = MediaId(1);
const PLAIN: MediaId = MediaId(2);
const VOICE: MediaId = MediaId(3);

fn t(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

fn synthetic(reason: &str) -> Provenance {
    Provenance {
        status: ProvenanceStatus::Synthetic,
        reasons: vec![reason.into()],
        asserted_by: None,
        segments: None,
        segments_complete: None,
    }
}

fn medium(id: MediaId, picture: bool, statement: Option<Provenance>) -> MediaItem {
    MediaItem {
        id,
        path: format!("m{}", id.0).into(),
        name: format!("m{}", id.0),
        info: MediaInfo {
            duration: t(10.0),
            container: "matroska,webm".into(),
            video: picture
                .then(|| VideoStreamInfo {
                    index: 0,
                    width: 160,
                    height: 90,
                    frame_rate: Some(RATE),
                    codec: "ffv1".into(),
                    pixel_format: "yuv420p".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: None,
                })
                .into_iter()
                .collect(),
            audio: (!picture)
                .then(|| AudioStreamInfo {
                    index: 0,
                    sample_rate: 48_000,
                    channels: 2,
                    codec: "pcm_f32le".into(),
                    bit_rate: None,
                    title: None,
                })
                .into_iter()
                .collect(),
            file_size: 1,
            is_still_image: false,
        },
        cursor: None,
        provenance: statement,
    }
}

fn picture(media: MediaId, start: f64, duration: f64, source_in: f64) -> Clip {
    let source = ClipSource::Media {
        media,
        video_stream: Some(0),
        audio_stream: None,
    };
    Clip::new(t(start), t(duration), source, t(source_in), Some(t(10.0)))
}

fn voice(start: f64, duration: f64) -> Clip {
    let source = ClipSource::Media {
        media: VOICE,
        video_stream: None,
        audio_stream: Some(0),
    };
    Clip::new(t(start), t(duration), source, Time::ZERO, Some(t(10.0)))
}

/// Track 1 shows a plain clip for two seconds and then a synthetic picture for two;
/// track 0 plays a synthetic voice over the first three seconds.
fn project() -> Project {
    let mut p = Project::default();
    p.media = vec![
        medium(PICTURE, true, Some(synthetic("ai-image"))),
        medium(PLAIN, true, None),
        medium(VOICE, false, Some(synthetic("ai-voice"))),
    ];
    p.timeline = Timeline::with_tracks(2);
    p.timeline
        .insert_clip(1, picture(PLAIN, 0.0, 2.0, 0.0))
        .unwrap();
    p.timeline
        .insert_clip(1, picture(PICTURE, 2.0, 2.0, 0.0))
        .unwrap();
    p.timeline.insert_clip(0, voice(0.0, 3.0)).unwrap();
    p
}

fn whole(p: &Project) -> Vec<String> {
    of_range(p, (Time::ZERO, t(4.0)), Some(RATE), true).reasons
}

fn range(p: &Project, from: f64, to: f64) -> Vec<String> {
    of_range(p, (t(from), t(to)), Some(RATE), true).reasons
}

const NONE: [&str; 0] = [];

#[test]
fn every_evaluated_synthetic_region_is_counted_and_nothing_else() {
    let p = project();
    assert_eq!(whole(&p), ["ai-image", "ai-voice"]);
    // By range: the voice alone, both, the picture alone, neither.
    assert_eq!(range(&p, 0.0, 2.0), ["ai-voice"]);
    assert_eq!(range(&p, 1.0, 3.0), ["ai-image", "ai-voice"]);
    assert_eq!(range(&p, 3.0, 4.0), ["ai-image"]);
    assert_eq!(range(&p, 4.0, 9.0), NONE);
    assert_eq!(range(&p, 2.0, 2.0), NONE);
    // An export of pictures alone, of sound alone, and of one picture.
    let all = (Time::ZERO, t(4.0));
    assert_eq!(of_range(&p, all, Some(RATE), false).reasons, ["ai-image"]);
    assert_eq!(of_range(&p, all, None, true).reasons, ["ai-voice"]);
    assert_eq!(of_frame(&p, t(1.0)).reasons, NONE);
    assert_eq!(of_frame(&p, t(2.0)).reasons, ["ai-image"]);

    // What is written into the file, and nothing when nothing is counted.
    let marking = of_range(&p, all, Some(RATE), true);
    assert!(marking.is_synthetic());
    assert_eq!(
        marking.tags(),
        [
            (
                "comment".to_owned(),
                "Contains AI-generated images and narration.".to_owned()
            ),
            ("synthetic_media".to_owned(), "true".to_owned()),
            ("ai_disclosure".to_owned(), "ai-image, ai-voice".to_owned()),
        ]
    );
    let none = of_range(&p, (t(4.0), t(9.0)), Some(RATE), true);
    assert!(!none.is_synthetic() && none.tags().is_empty());
}

#[test]
fn media_that_say_nothing_or_something_else_are_not_counted() {
    for status in [
        ProvenanceStatus::Unknown,
        ProvenanceStatus::DeclaredNonSynthetic,
    ] {
        let mut p = project();
        for item in &mut p.media {
            if let Some(statement) = &mut item.provenance {
                statement.status = status;
            }
        }
        assert_eq!(whole(&p), NONE);
    }
    let mut p = project();
    for item in &mut p.media {
        item.provenance = None;
    }
    assert_eq!(whole(&p), NONE);
    // A reason of a later version of the format is passed on as it is, in the
    // reference's order.
    let mut p = project();
    p.media[0].provenance.as_mut().unwrap().reasons = vec!["zz-later".into(), "ai-image".into()];
    assert_eq!(whole(&p), ["ai-image", "ai-voice", "zz-later"]);
}

#[test]
fn hidden_and_muted_and_silent_and_transparent_are_not_counted() {
    let mut p = project();
    p.timeline.tracks[1].hidden = true;
    assert_eq!(whole(&p), ["ai-voice"]);
    let mut p = project();
    p.timeline.tracks[0].muted = true;
    assert_eq!(whole(&p), ["ai-image"]);
    // A hidden sound track still sounds, a muted picture track still shows.
    let mut p = project();
    p.timeline.tracks[0].hidden = true;
    p.timeline.tracks[1].muted = true;
    assert_eq!(whole(&p), ["ai-image", "ai-voice"]);
    let mut p = project();
    p.timeline.tracks[0].volume = 0.0;
    assert_eq!(whole(&p), ["ai-image"]);

    // A clip at volume 0, and one whose every volume key is 0.
    let mut p = project();
    p.timeline.tracks[0].clips[0].audio.volume.value = 0.0;
    assert_eq!(whole(&p), ["ai-image"]);
    let key = |seconds: f64, value: f32| Keyframe {
        time: t(seconds),
        value,
        easing: ct_model::Easing::Linear,
    };
    p.timeline.tracks[0].clips[0].audio.volume.keyframes = vec![key(0.0, 0.0), key(3.0, 0.0)];
    assert_eq!(whole(&p), ["ai-image"]);
    // A fade from nothing is sound: in doubt the export is marked.
    p.timeline.tracks[0].clips[0].audio.volume.keyframes = vec![key(0.0, 0.0), key(3.0, 1.0)];
    assert_eq!(whole(&p), ["ai-image", "ai-voice"]);

    // A picture at opacity 0 is not decoded. With keys it counts on the frames it
    // is drawn on: here from one second into the clip.
    let mut p = project();
    p.timeline.tracks[1].clips[1].transform.opacity.value = 0.0;
    assert_eq!(whole(&p), ["ai-voice"]);
    p.timeline.tracks[1].clips[1].transform.opacity.keyframes =
        vec![key(0.0, 0.0), key(1.0, 0.0), key(2.0, 1.0)];
    assert_eq!(range(&p, 2.0, 3.0), ["ai-voice"]);
    assert_eq!(range(&p, 3.0, 3.5), ["ai-image"]);
}

#[test]
fn an_edit_that_removes_every_synthetic_region_removes_the_marking() {
    let mut p = project();
    let ids: Vec<_> = [
        &p.timeline.tracks[1].clips[1],
        &p.timeline.tracks[0].clips[0],
    ]
    .map(|clip| clip.id)
    .to_vec();
    p.timeline.delete_clips(&ids[..1]).unwrap();
    assert_eq!(whole(&p), ["ai-voice"]);
    p.timeline.delete_clips(&ids[1..]).unwrap();
    assert_eq!(whole(&p), NONE);
    // The media are still in the project, and still say what they said.
    assert!(p.media.iter().filter(|m| m.provenance.is_some()).count() == 2);
}

#[test]
fn a_held_frame_of_a_synthetic_clip_is_counted() {
    let mut p = project();
    // Only a still of the synthetic picture is left of it, held for a second.
    let synthetic = p.timeline.tracks[1].clips[1].id;
    p.timeline.delete_clips(&[synthetic]).unwrap();
    let mut still = picture(PICTURE, 5.0, 1.0, 0.5);
    still.speed = Speed::STILL;
    p.timeline.insert_clip(1, still).unwrap();
    assert_eq!(range(&p, 5.0, 6.0), ["ai-image"]);
    assert_eq!(range(&p, 5.5, 5.6), ["ai-image"]);
    assert_eq!(range(&p, 4.0, 5.0), NONE);
    // With segments, the held frame counts where its own time lies.
    let statement = p.media[0].provenance.as_mut().unwrap();
    statement.segments = Some(vec![Segment {
        stream: Stream::Video,
        start: t(1.0),
        duration: t(1.0),
        reasons: vec!["ai-image".into()],
    }]);
    assert_eq!(range(&p, 5.0, 6.0), NONE);
    p.timeline.tracks[1].clips[1].source_in = t(1.5);
    assert_eq!(range(&p, 5.0, 6.0), ["ai-image"]);
}

#[test]
fn a_transition_into_a_synthetic_clip_is_counted_where_its_picture_shows() {
    let between = |kind| {
        let mut p = project();
        p.timeline.tracks[0].clips.clear();
        let fade = Some(Transition {
            kind,
            duration: t(1.0),
            easing: None,
        });
        p.timeline.tracks[1].clips[0].transitions.end = fade;
        p.timeline.tracks[1].clips[1].transitions.start = fade;
        assert!(p.timeline.tracks[1].transition_between(0).is_some());
        p
    };
    // A dissolve shows the incoming picture from half a second before the cut.
    let dissolve = between(TransitionKind::Fade);
    assert_eq!(range(&dissolve, 0.0, 1.5), NONE);
    assert_eq!(range(&dissolve, 1.5, 2.0), ["ai-image"]);
    assert_eq!(range(&dissolve, 1.9, 2.0), ["ai-image"]);
    // A fade through black shows each side in its own half only.
    let through = between(TransitionKind::FadeThroughBlack);
    assert_eq!(range(&through, 0.0, 2.0), NONE);
    assert_eq!(range(&through, 2.0, 2.5), ["ai-image"]);
    // And out of a synthetic clip: the outgoing picture shows after the cut in a
    // dissolve, and not in a fade through black.
    let reversed = |kind| {
        let mut p = between(kind);
        p.media[0].provenance = None;
        p.media[1].provenance = Some(synthetic("ai-image"));
        p
    };
    assert_eq!(
        range(&reversed(TransitionKind::Fade), 2.0, 2.5),
        ["ai-image"]
    );
    assert_eq!(range(&reversed(TransitionKind::Fade), 2.5, 4.0), NONE);
    assert_eq!(
        range(&reversed(TransitionKind::FadeThroughBlack), 2.0, 4.0),
        NONE
    );
}

#[test]
fn a_medium_with_segments_is_counted_only_inside_them() {
    let mut p = project();
    // Of the picture, source seconds 1 to 1.5 are synthetic; of the voice, 2 to 5.
    for (item, stream, start, duration) in [
        (0, Stream::Video, 1.0, 0.5),
        (2, Stream::Audio(0), 2.0, 3.0),
    ] {
        let statement = p.media[item].provenance.as_mut().unwrap();
        let reasons = statement.reasons.clone();
        statement.segments = Some(vec![Segment {
            stream,
            start: t(start),
            duration: t(duration),
            reasons,
        }]);
    }
    // The picture clip shows source 0 to 2 from second 2 on; the voice plays
    // source 0 to 3 from the start.
    assert_eq!(range(&p, 2.0, 3.0), ["ai-voice"]);
    assert_eq!(range(&p, 0.0, 2.0), NONE);
    assert_eq!(range(&p, 3.0, 3.5), ["ai-image"]);
    assert_eq!(range(&p, 3.5, 4.0), NONE);
    assert_eq!(whole(&p), ["ai-image", "ai-voice"]);
    // Whether the segments are said to be complete makes no difference to what is
    // counted: outside them the medium is unknown at most.
    for complete in [Some(true), Some(false), None] {
        for item in [0, 2] {
            p.media[item].provenance.as_mut().unwrap().segments_complete = complete;
        }
        assert_eq!(range(&p, 0.0, 2.0), NONE);
        assert_eq!(range(&p, 3.5, 4.0), NONE);
    }
    // A segment of another stream of the medium does not count for this one.
    let statement = p.media[2].provenance.as_mut().unwrap();
    statement.segments.as_mut().unwrap()[0].stream = Stream::Audio(1);
    assert_eq!(whole(&p), ["ai-image"]);
    // A clip moved inside the file moves what it counts.
    p.timeline.tracks[1].clips[1].source_in = t(1.5);
    assert_eq!(whole(&p), NONE);
}

#[test]
fn sound_beyond_the_end_of_its_file_is_silence() {
    let mut p = project();
    p.timeline.tracks[1].clips.clear();
    // The file holds ten seconds; the clip is laid over twelve from second 9 on.
    p.media[2].info.duration = t(10.0);
    let clip = &mut p.timeline.tracks[0].clips[0];
    (clip.source_in, clip.source_len) = (t(9.0), Some(t(12.0)));
    assert_eq!(range(&p, 0.0, 1.0), ["ai-voice"]);
    assert_eq!(range(&p, 1.0, 3.0), NONE);
}

#[test]
fn nested_timelines_are_followed_with_their_own_tracks() {
    let inner = project();
    let group = |timeline: Timeline| {
        let source = ClipSource::Group(Box::new(Group {
            timeline,
            canvas: None,
        }));
        Clip::new(t(10.0), t(4.0), source, Time::ZERO, Some(t(4.0)))
    };
    let mut p = project();
    p.timeline.tracks[0].clips.clear();
    p.timeline.tracks[1].clips.clear();
    p.timeline
        .insert_clip(1, group(inner.timeline.clone()))
        .unwrap();
    assert_eq!(range(&p, 10.0, 14.0), ["ai-image", "ai-voice"]);
    assert_eq!(range(&p, 10.0, 12.0), ["ai-voice"]);
    assert_eq!(range(&p, 13.0, 14.0), ["ai-image"]);
    assert_eq!(range(&p, 0.0, 10.0), NONE);
    // A track muted or hidden inside the group is so in the export.
    let mut quiet = inner.timeline.clone();
    quiet.tracks[0].muted = true;
    quiet.tracks[1].hidden = true;
    p.timeline.tracks[1].clips.clear();
    p.timeline.insert_clip(1, group(quiet)).unwrap();
    assert_eq!(range(&p, 10.0, 14.0), NONE);
    // And the group's own track: hidden, its pictures go and its sound stays.
    p.timeline.tracks[1].clips.clear();
    p.timeline.insert_clip(1, group(inner.timeline)).unwrap();
    p.timeline.tracks[1].hidden = true;
    assert_eq!(range(&p, 10.0, 14.0), ["ai-voice"]);
    p.timeline.tracks[1].muted = true;
    assert_eq!(range(&p, 10.0, 14.0), NONE);
}

#[test]
fn media_used_as_a_matte_and_frozen_frames_are_counted() {
    use ct_model::effects::FreezeRegion;
    use ct_model::matte::Matte;
    // A plain clip masked by the synthetic picture.
    let mut p = project();
    p.timeline.tracks[0].clips.clear();
    let synthetic = p.timeline.tracks[1].clips[1].id;
    p.timeline.delete_clips(&[synthetic]).unwrap();
    assert_eq!(whole(&p), NONE);
    p.timeline.tracks[1].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Media(PICTURE),
        mode: Default::default(),
    });
    assert_eq!(range(&p, 0.0, 2.0), ["ai-image"]);
    // A frozen region shows a frame from elsewhere in the clip's own medium.
    let mut p = project();
    p.timeline.tracks[0].clips.clear();
    let statement = p.media[0].provenance.as_mut().unwrap();
    statement.segments = Some(vec![Segment {
        stream: Stream::Video,
        start: t(8.0),
        duration: t(1.0),
        reasons: vec!["ai-image".into()],
    }]);
    assert_eq!(whole(&p), NONE);
    p.timeline.tracks[1].clips[1].effects.freeze = Some(FreezeRegion {
        frame: t(8.5),
        ..Default::default()
    });
    assert_eq!(range(&p, 2.0, 4.0), ["ai-image"]);
}

/// Measure the first (uncached) dialog query for a one-hour cut. Moving the
/// synthetic picture to the end exercises the full frame/clip traversal.
#[test]
#[ignore = "manual export dialog timing"]
fn hour_long_cut_marking_time() {
    let mut p = project();
    p.timeline = Timeline::with_tracks(2);
    for index in 0..720 {
        let id = if index == 719 { PICTURE } else { PLAIN };
        p.timeline
            .insert_clip(1, picture(id, index as f64 * 5.0, 5.0, 0.0))
            .unwrap();
    }
    let now = std::time::Instant::now();
    let marking = of_range(&p, (Time::ZERO, t(3600.0)), Some(FrameRate::FPS_30), true);
    eprintln!("3600 s, 720 clips, 108000 frames: {:?}", now.elapsed());
    assert_eq!(marking.reasons, ["ai-image"]);
}

const PLATE: MediaId = MediaId(4);
const MUSIC: MediaId = MediaId(5);
const INTRO: MediaId = MediaId(6);

fn sound_of(media: MediaId, start: f64, duration: f64) -> Clip {
    let source = ClipSource::Media {
        media,
        video_stream: None,
        audio_stream: Some(0),
    };
    Clip::new(t(start), t(duration), source, Time::ZERO, Some(t(10.0)))
}

/// The placements of the B1 provenance cases (`b1-recording-cases.json`): a
/// synthetic plate on the picture track, a synthetic voice on an audible track,
/// synthetic music on a muted track and a synthetic intro before the range.
fn b1_project(plate_start: f64, plate_end: f64) -> Project {
    let mut p = Project::default();
    p.media = vec![
        medium(PLATE, true, Some(synthetic("ai-image"))),
        medium(VOICE, false, Some(synthetic("ai-voice"))),
        medium(MUSIC, false, Some(synthetic("ai-music"))),
        medium(INTRO, true, Some(synthetic("ai-video"))),
    ];
    p.timeline = Timeline::with_tracks(3);
    p.timeline
        .insert_clip(2, picture(PLATE, plate_start, plate_end - plate_start, 0.0))
        .unwrap();
    p.timeline
        .insert_clip(2, picture(INTRO, 0.2, 0.8, 0.0))
        .unwrap();
    p.timeline.insert_clip(0, voice(3.0, 2.0)).unwrap();
    p.timeline
        .insert_clip(1, sound_of(MUSIC, 2.0, 2.0))
        .unwrap();
    p.timeline.tracks[1].muted = true;
    p
}

fn segment(stream: Stream, start: i64, duration: i64, reason: &str) -> Segment {
    Segment {
        stream,
        start: Time(start),
        duration: Time(duration),
        reasons: vec![reason.into()],
    }
}

fn clock(frames: u64, audio_end: i64) -> RecordingClock {
    RecordingClock {
        frame_rate: RATE,
        frames,
        sample_rate: 48_000,
        audio_end: Time(audio_end),
    }
}

#[test]
fn b1_imported_synthetic_on_4s_medium() {
    let p = b1_project(5.0, 6.0);
    let range = (Time(1_128_960_000), Time(3_951_360_000));
    let found = segments(&p, range, clock(120, 2_822_400_000));
    assert_eq!(
        found,
        [
            segment(Stream::Video, 2_399_040_000, 423_360_000, "ai-image"),
            segment(Stream::Audio(0), 987_840_000, 1_411_200_000, "ai-voice"),
        ]
    );
    // The segments name exactly what the file is marked for.
    assert_eq!(
        of_range(&p, range, Some(RATE), true).reasons,
        ["ai-image", "ai-voice"]
    );
}

#[test]
fn b1_imported_synthetic_partial_last_frame() {
    let p = b1_project(8.0, 10.0);
    let range = (Time(1_128_960_000), Time(6_604_416_000));
    let found = segments(&p, range, clock(233, 5_475_456_000));
    assert_eq!(
        found,
        [
            // Frames 192 to 232; the last one is partial and ends after the range.
            segment(Stream::Video, 4_515_840_000, 964_320_000, "ai-image"),
            segment(Stream::Audio(0), 987_840_000, 1_411_200_000, "ai-voice"),
        ]
    );
}

#[test]
fn recording_segments_split_where_reasons_change_and_join_where_they_do_not() {
    let mut p = b1_project(5.0, 6.0);
    // A second synthetic sound that overlaps the voice from 4 s to 6 s, and a
    // second plate clip that continues the first without a gap.
    p.timeline.tracks[1].muted = false;
    p.timeline.tracks[1].clips.clear();
    p.timeline
        .insert_clip(1, sound_of(MUSIC, 4.0, 2.0))
        .unwrap();
    p.timeline
        .insert_clip(2, picture(PLATE, 6.0, 1.0, 1.0))
        .unwrap();
    let found = segments(&p, (Time::ZERO, t(8.0)), clock(240, t(8.0).ticks()));
    let pair = |a: &str, b: &str| vec![a.to_owned(), b.to_owned()];
    assert_eq!(
        found,
        [
            segment(Stream::Video, t(0.2).ticks(), t(0.8).ticks(), "ai-video"),
            segment(Stream::Video, t(5.0).ticks(), t(2.0).ticks(), "ai-image"),
            segment(Stream::Audio(0), t(3.0).ticks(), t(1.0).ticks(), "ai-voice"),
            Segment {
                stream: Stream::Audio(0),
                start: t(4.0),
                duration: t(1.0),
                reasons: pair("ai-music", "ai-voice"),
            },
            segment(Stream::Audio(0), t(5.0).ticks(), t(1.0).ticks(), "ai-music"),
        ]
    );
}

#[test]
fn recording_segments_are_empty_without_synthetic_media() {
    let mut p = b1_project(5.0, 6.0);
    for item in &mut p.media {
        item.provenance = None;
    }
    assert!(segments(&p, (Time::ZERO, t(8.0)), clock(240, t(8.0).ticks())).is_empty());
}
