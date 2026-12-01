//! Format 46: per-clip channel modes and the voice equalizer are written only when
//! used, and older files load unchanged.

use super::*;
use crate::audio::{ChannelMode, Equalizer};
use crate::{Clip, ClipSource, MediaInfo, Time};

/// A project with one audio clip of 4 s (format 1 as it is).
fn voice_project() -> Project {
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(1),
        path: "voice.wav".into(),
        name: "voice.wav".into(),
        info: MediaInfo {
            duration: Time::from_seconds(10.0),
            container: "wav".into(),
            video: vec![],
            audio: vec![],
            file_size: 0,
            is_still_image: false,
        },
        cursor: None,
        provenance: None,
    });
    let clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(4.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: None,
            audio_stream: Some(0),
        },
        Time::ZERO,
        Some(Time::from_seconds(10.0)),
    );
    project.timeline.insert_clip(0, clip).unwrap();
    project
}

fn audio(project: &mut Project) -> &mut crate::timeline::AudioProps {
    &mut project.timeline.tracks[0].clips[0].audio
}

#[test]
fn version_46_only_when_a_channel_mode_or_equalizer_is_used() {
    let plain = voice_project();
    assert_eq!(plain.required_version(), 1);
    let json = plain.to_json(None).unwrap();
    assert!(json.contains("\"version\": 1,"), "{json}");
    assert!(!json.contains("channels") && !json.contains("equalizer"));

    for mode in [
        ChannelMode::LeftToBoth,
        ChannelMode::RightToBoth,
        ChannelMode::MonoSum,
    ] {
        let mut project = voice_project();
        audio(&mut project).channels = mode;
        assert_eq!(project.required_version(), 46, "{mode:?}");
    }
    // Explicitly stereo is the default: nothing to write.
    let mut stereo = voice_project();
    audio(&mut stereo).channels = ChannelMode::Stereo;
    assert_eq!(stereo.required_version(), 1);

    let mut equalized = voice_project();
    audio(&mut equalized).effects.equalizer = Some(Equalizer::default());
    assert_eq!(equalized.required_version(), 46);
    // Even a flat equalizer is written, so it needs the format that knows it.
    audio(&mut equalized).effects.equalizer = Some(Equalizer {
        high_pass: false,
        ..Default::default()
    });
    assert_eq!(equalized.required_version(), 46);

    // Inside a group, and on the color clip an effect preset keeps its audio on.
    let mut nested = voice_project();
    audio(&mut nested).channels = ChannelMode::MonoSum;
    let id = nested.timeline.tracks[0].clips[0].id;
    nested.timeline.group_clips(&[id]).unwrap();
    assert_eq!(nested.required_version(), 46);
    let mut preset = Project::default();
    let mut color = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    color.audio.effects.equalizer = Some(Equalizer::default());
    preset.timeline.insert_clip(0, color).unwrap();
    assert_eq!(preset.required_version(), 46);
}

#[test]
fn channel_modes_and_equalizers_round_trip() {
    let mut project = voice_project();
    let props = audio(&mut project);
    props.channels = ChannelMode::LeftToBoth;
    props.effects.equalizer = Some(Equalizer {
        high_pass: true,
        high_pass_hz: 100.0,
        low_db: -2.5,
        mid_db: 3.0,
        mid_hz: 2800.0,
        high_db: 1.5,
    });
    let json = project.to_json(None).unwrap();
    assert!(json.contains("\"version\": 46,"), "{json}");
    assert!(json.contains("\"channels\": \"LeftToBoth\""), "{json}");
    assert!(json.contains("\"equalizer\": {"), "{json}");
    let loaded = Project::from_json(&json, None).unwrap();
    assert_eq!(loaded, project);
    assert_eq!(loaded.to_json(None).unwrap(), json);

    // Removing both writes the older format again.
    let mut removed = loaded;
    let props = audio(&mut removed);
    props.channels = ChannelMode::Stereo;
    props.effects.equalizer = None;
    assert_eq!(removed.required_version(), 1);
}

#[test]
fn older_files_load_with_stereo_and_no_equalizer_and_stay_old() {
    let json = r#"{
      "version": 45,
      "settings": { "canvas": [1280, 720], "frame_rate": { "num": 30, "den": 1 },
                    "sample_rate": 48000, "background": [0, 0, 0, 255] },
      "media": [],
      "timeline": { "tracks": [ { "id": 1, "clips": [ {
        "id": 2, "start": 0, "duration": 705600000,
        "source": { "Media": { "media": 1, "video_stream": null, "audio_stream": 0 } },
        "source_in": 0, "source_len": 7056000000,
        "audio": { "volume": { "value": 1.0 },
                   "effects": { "compressor": { "threshold_db": -18.0 } } } } ] } ] }
    }"#;
    let project = Project::from_json(json, None).unwrap();
    let clip = &project.timeline.tracks[0].clips[0];
    assert_eq!(clip.audio.channels, ChannelMode::Stereo);
    assert_eq!(clip.audio.effects.equalizer, None);
    assert!(clip.audio.effects.compressor.is_some());
    // Saved again, it keeps the oldest format that holds it.
    assert_eq!(project.required_version(), 1);
    let saved = project.to_json(None).unwrap();
    assert!(saved.contains("\"version\": 1,"), "{saved}");
    assert!(!saved.contains("channels") && !saved.contains("equalizer"));
}

#[test]
fn format_45_files_cannot_hold_the_new_settings() {
    let mut project = voice_project();
    audio(&mut project).channels = ChannelMode::RightToBoth;
    let json = project
        .to_json(None)
        .unwrap()
        .replace("\"version\": 46", "\"version\": 45");
    assert!(matches!(
        Project::from_json(&json, None),
        Err(ProjectError::Invalid(message)) if message.contains("format 46")
    ));
    let mut project = voice_project();
    audio(&mut project).effects.equalizer = Some(Equalizer::default());
    let json = project
        .to_json(None)
        .unwrap()
        .replace("\"version\": 46", "\"version\": 45");
    assert!(Project::from_json(&json, None).is_err());
}

#[test]
fn hand_edited_equalizer_settings_are_repaired_when_loading() {
    let mut project = voice_project();
    audio(&mut project).effects.equalizer = Some(Equalizer::default());
    let json = project
        .to_json(None)
        .unwrap()
        .replace("\"high_pass_hz\": 80.0", "\"high_pass_hz\": 5000.0");
    let json = json.replace("\"low_db\": 0.0", "\"low_db\": -99.0");
    let loaded = Project::from_json(&json, None).unwrap();
    let eq = loaded.timeline.tracks[0].clips[0]
        .audio
        .effects
        .equalizer
        .unwrap();
    assert_eq!(eq.high_pass_hz, 300.0);
    assert_eq!(eq.low_db, -12.0);
}
