use super::*;
use ct_model::{
    Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, SyncGroupId,
    media::{AudioStreamInfo, VideoStreamInfo},
};
use std::path::PathBuf;
fn fixture() -> (Project, Vec<ClipId>, Vec<ClipId>) {
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(7),
        path: PathBuf::from("unopened-ripple-metadata.bin"),
        name: "Declared metadata only".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(8000),
            container: "declared".into(),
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
    project.timeline = ct_model::Timeline::with_tracks(2);
    let mut video = Vec::new();
    let mut audio = Vec::new();
    for index in 0..5 {
        video.push(
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::from_millis(index * 1000),
                        Time::from_millis(1000),
                        ClipSource::Media {
                            media: MediaId(7),
                            video_stream: Some(3),
                            audio_stream: None,
                        },
                        Time::from_millis(index * 1000),
                        Some(Time::from_millis(8000)),
                    ),
                )
                .unwrap(),
        );
        audio.push(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::from_millis(index * 1000),
                        Time::from_millis(1000),
                        ClipSource::Media {
                            media: MediaId(7),
                            video_stream: None,
                            audio_stream: Some(11),
                        },
                        Time::from_millis(index * 1000),
                        Some(Time::from_millis(8000)),
                    ),
                )
                .unwrap(),
        );
    }
    project.timeline.link_clips(&[video[0], audio[0]]).unwrap();
    project.timeline.tracks[0].clips[2].sync_group = Some(SyncGroupId(90));
    project.timeline.tracks[1].clips[2].sync_group = Some(SyncGroupId(90));
    project.timeline.captions.add(
        Time::from_millis(1100),
        Time::from_millis(1900),
        "retained B".into(),
    );
    project
        .timeline
        .add_marker(Time::from_millis(3500), "lane marker remains global");
    (project, video, audio)
}
#[test]
fn ripple_delete_noncontiguous_closure_model_order_and_source_clocks_are_atomic_and_checked() {
    let (original, video, audio) = fixture();
    let requested = [U64(video[0].0), U64(video[2].0)];
    let mut expected = original.clone();
    let normal = expected
        .timeline
        .ripple_delete_clips(&[video[0], video[2]])
        .unwrap();
    let mut actual = original.clone();
    assert_eq!(
        remove(&mut actual, &requested).unwrap(),
        normal.iter().map(|clip| clip.id).collect::<Vec<_>>()
    );
    assert_eq!(actual, expected);
    assert_eq!(
        normal.iter().map(|clip| clip.id).collect::<Vec<_>>(),
        vec![video[2], video[0], audio[2], audio[0]]
    );
    assert_eq!(actual.timeline.clip(video[1]).unwrap().start, Time::ZERO);
    assert_eq!(
        actual.timeline.clip(video[3]).unwrap().start,
        Time::from_millis(1000)
    );
    assert_eq!(
        actual.timeline.clip(video[1]).unwrap().source_in,
        Time::from_millis(1000)
    );
    assert_eq!(
        actual.timeline.captions.cues[0].start,
        Time::from_millis(100)
    );
    assert_eq!(actual.timeline.captions.cues[0].end, Time::from_millis(900));
    assert_eq!(actual.timeline.markers[0].time, Time::from_millis(3500));
    assert_eq!(actual.media, original.media);
    for reason in 0..4 {
        let mut actual = original.clone();
        match reason {
            0 => actual.timeline.tracks[1].locked = true,
            1 => actual.timeline.tracks[0].clips[4].start = Time(i64::MAX),
            2 => actual.timeline.tracks[1].clips[0].id = video[0],
            3 => {
                actual.timeline.tracks[0].clips[4]
                    .transform
                    .scale
                    .set_at(Time(i64::MAX), 2.0, true)
            }
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&actual).unwrap();
        assert!(remove(&mut actual, &requested).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
    }
    for requested in [
        vec![],
        vec![U64(0)],
        vec![U64(video[0].0), U64(video[0].0)],
        vec![U64(u64::MAX)],
    ] {
        let mut actual = original.clone();
        assert!(remove(&mut actual, &requested).is_err());
        assert_eq!(actual, original);
    }
}
