use super::*;
use ct_model::{
    ClipMarker, FrameRate, MarkerId, MediaId, MediaInfo, MediaItem, Speed, SyncGroupId,
    media::{AudioStreamInfo, VideoStreamInfo},
};
use std::path::PathBuf;

fn fixture() -> (Project, ClipId) {
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(7),
        path: PathBuf::from("unopened-generated-metadata.bin"),
        name: "Declared metadata only".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(4000),
            container: "declared-test".into(),
            file_size: 0,
            is_still_image: false,
            video: vec![VideoStreamInfo {
                index: 3,
                width: 32,
                height: 24,
                frame_rate: Some(FrameRate::FPS_30),
                codec: "declared".into(),
                pixel_format: "declared".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![AudioStreamInfo {
                index: 11,
                sample_rate: 48000,
                channels: 2,
                codec: "declared".into(),
                bit_rate: None,
                title: None,
            }],
        },
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::from_millis(200),
        Time::from_millis(1000),
        ClipSource::Media {
            media: MediaId(7),
            video_stream: Some(3),
            audio_stream: Some(11),
        },
        Time::from_millis(500),
        Some(Time::from_millis(4000)),
    );
    clip.speed = Speed::from_ppm(2_000_000);
    clip.audio.volume.value = 0.75;
    clip.audio.effects.limiter = Some(ct_model::audio::Limiter::default());
    clip.markers.push(ClipMarker {
        id: MarkerId(19),
        source_time: Time::from_millis(600),
        label: "retained source marker".into(),
    });
    let id = project.timeline.insert_clip(1, clip).unwrap();
    project.timeline.captions.add(
        Time::from_millis(250),
        Time::from_millis(800),
        "manual caption".into(),
    );
    (project, id)
}

#[test]
fn detach_audio_uses_exact_normal_model_ids_and_preserves_trim_speed_audio_and_captions() {
    let (original, id) = fixture();
    let mut expected = original.clone();
    let normal_id = expected.timeline.detach_audio(id).unwrap();
    let mut actual = original.clone();
    let (audio, track) = detach(&mut actual, id).unwrap();
    assert_eq!(audio, normal_id);
    assert_eq!(track, original.timeline.tracks[0].id);
    assert_eq!(actual, expected);
    let sound = &actual.timeline.tracks[0].clips[0];
    let picture = &actual.timeline.tracks[1].clips[0];
    let before = &original.timeline.tracks[1].clips[0];
    assert_eq!(sound.start, before.start);
    assert_eq!(sound.duration, before.duration);
    assert_eq!(sound.source_in, before.source_in);
    assert_eq!(sound.source_len, before.source_len);
    assert_eq!(sound.speed, before.speed);
    assert_eq!(sound.audio, before.audio);
    assert_eq!(picture.audio, before.audio);
    assert_eq!(picture.markers, before.markers);
    assert!(sound.markers.is_empty());
    assert_eq!(actual.timeline.captions, original.timeline.captions);
    let bytes = serde_json::to_vec(&actual).unwrap();
    assert!(detach(&mut actual, id).is_err());
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
}

#[test]
fn detach_audio_refuses_bad_bindings_locks_recording_sync_and_unsafe_clocks_atomically() {
    let (original, id) = fixture();
    for reason in 0..8 {
        let mut actual = original.clone();
        match reason {
            0 => actual.timeline.tracks[0].locked = true,
            1 => actual.timeline.tracks[1].locked = true,
            2 => actual.media[0].info.audio[0].index = 0,
            3 => actual.media.push(actual.media[0].clone()),
            4 => actual.timeline.tracks[1].clips[0].sync_group = Some(SyncGroupId(99)),
            5 => actual.timeline.tracks[1].clips[0].start = Time(i64::MAX),
            6 => {
                let duplicate = actual.timeline.tracks[1].clips[0].clone();
                actual.timeline.tracks[0].clips.push(duplicate);
            }
            7 => actual.timeline.tracks[1].clips[0].source_in = Time(i64::MAX),
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&actual).unwrap();
        assert!(detach(&mut actual, id).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
    }
    let mut actual = original.clone();
    actual.timeline.add_track(2);
    let partner = actual
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    actual.timeline.link_clips(&[id, partner]).unwrap();
    actual.timeline.tracks[2].locked = true;
    let before = serde_json::to_vec(&actual).unwrap();
    assert_eq!(detach(&mut actual, id).unwrap_err(), EditError::Locked);
    assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
}
