use super::*;
use ct_model::{
    Clip, FrameRate, MediaId, MediaInfo, MediaItem, Time,
    cursor_effects::{CursorHighlight, CursorSpotlight},
    media::VideoStreamInfo,
};
use std::path::PathBuf;
fn fixture() -> (Project, ClipId) {
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(17),
        path: PathBuf::from("unopened-screen.bin"),
        name: "Declared recording".into(),
        cursor: Some(PathBuf::from("absent-declared-cursor.ctcursor")),
        info: MediaInfo {
            duration: Time::from_millis(2000),
            container: "declared".into(),
            file_size: 0,
            is_still_image: false,
            audio: vec![],
            video: vec![
                VideoStreamInfo {
                    index: 3,
                    width: 32,
                    height: 24,
                    frame_rate: Some(FrameRate::FPS_30),
                    codec: "not decoded".into(),
                    pixel_format: "not decoded".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: Some(ct_model::media::stream_title::SCREEN.into()),
                },
                VideoStreamInfo {
                    index: 7,
                    width: 32,
                    height: 24,
                    frame_rate: Some(FrameRate::FPS_30),
                    codec: "not decoded".into(),
                    pixel_format: "not decoded".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: Some(ct_model::media::stream_title::WEBCAM.into()),
                },
            ],
        },
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Media {
            media: MediaId(17),
            video_stream: Some(3),
            audio_stream: None,
        },
        Time::ZERO,
        Some(Time::from_millis(2000)),
    );
    clip.cursor.smoothing = -0.0;
    clip.cursor.highlight = Some(CursorHighlight::default());
    clip.cursor.spotlight = Some(CursorSpotlight::default());
    clip.cursor
        .path
        .points
        .push(ct_model::cursor_edit::CursorPointEdit {
            time: Time(7),
            position: Some([0.25, 0.5]),
        });
    clip.transform.position.set_at(Time(3), [10.0, 20.0], true);
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.captions.add(
        Time::ZERO,
        Time::from_millis(500),
        "retained caption".into(),
    );
    (project, id)
}
#[test]
fn cursor_scalar_changes_preserve_other_fields_noop_bits_and_refuse_unqualified_or_nonfinite_state()
{
    let (original, id) = fixture();
    let mut actual = original.clone();
    assert!(!hidden(&mut actual, id, false).unwrap());
    assert!(!scale(&mut actual, id, 1_000_000).unwrap());
    assert!(!smoothing(&mut actual, id, 0).unwrap());
    assert_eq!(
        actual.timeline.tracks[0].clips[0]
            .cursor
            .smoothing
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].cursor.hidden = true;
    expected.timeline.tracks[0].clips[0].cursor.scale = 1.6;
    expected.timeline.tracks[0].clips[0].cursor.smoothing = 0.6;
    assert!(hidden(&mut actual, id, true).unwrap());
    assert!(scale(&mut actual, id, 1_600_000).unwrap());
    assert!(smoothing(&mut actual, id, 600_000).unwrap());
    assert_eq!(actual, expected);
    for reason in 0..8 {
        let mut actual = original.clone();
        match reason {
            0 => actual.timeline.tracks[0].locked = true,
            1 => {
                let duplicate = actual.timeline.tracks[0].clips[0].clone();
                actual.timeline.tracks[1].clips.push(duplicate);
            }
            2 => actual.media[0].cursor = None,
            3 => {
                actual.timeline.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(17),
                    video_stream: Some(7),
                    audio_stream: None,
                }
            }
            4 => actual.media.push(actual.media[0].clone()),
            5 => actual.timeline.tracks[0].clips[0].cursor.scale = f32::NAN,
            6 => actual.timeline.tracks[0].clips[0].cursor.smoothing = f32::INFINITY,
            7 => actual.timeline.tracks[0].clips[0].source = ClipSource::Color([1, 2, 3, 255]),
            _ => unreachable!(),
        }
        let bytes = serde_json::to_vec(&actual).unwrap();
        assert!(hidden(&mut actual, id, false).is_err());
        assert!(scale(&mut actual, id, 1_000_000).is_err());
        assert!(smoothing(&mut actual, id, 0).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    }
    let mut actual = original.clone();
    for id in [ClipId(0), ClipId(u64::MAX)] {
        assert!(hidden(&mut actual, id, false).is_err());
    }
    for value in [249_999, 4_000_001] {
        assert!(scale(&mut actual, id, value).is_err());
    }
    assert!(smoothing(&mut actual, id, 1_000_001).is_err());
    assert_eq!(actual, original);
    actual.timeline.tracks[0].clips[0].cursor.scale = 100.0;
    actual.timeline.tracks[0].clips[0].cursor.smoothing = 2.0;
    assert!(scale(&mut actual, id, 1_000_000).unwrap());
    assert_eq!(actual.timeline.tracks[0].clips[0].cursor.smoothing, 2.0);
    let raw = super::super::super::protocol::ClipCursorControls::from_saved(
        &actual.timeline.tracks[0].clips[0].cursor,
    );
    assert_eq!(raw.smoothing.unwrap().as_str(), "2");
}
