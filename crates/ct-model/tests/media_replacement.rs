use ct_model::media_replacement::{CursorPolicy, MediaReplacementError};
use ct_model::{
    AudioStreamInfo, Clip, ClipSource, Group, MediaId, MediaInfo, MediaItem, Project, Speed, Time,
    VideoStreamInfo,
};

#[path = "media_replacement/clipboard.rs"]
mod clipboard;

fn t(s: f64) -> Time {
    Time::from_seconds(s)
}
fn info() -> MediaInfo {
    MediaInfo {
        duration: t(12.0),
        container: "matroska".into(),
        file_size: 100,
        is_still_image: false,
        video: vec![VideoStreamInfo {
            index: 0,
            width: 640,
            height: 360,
            frame_rate: None,
            codec: "raw".into(),
            pixel_format: "rgba".into(),
            rotation: 0,
            bit_rate: None,
            title: Some("Screen".into()),
        }],
        audio: vec![
            AudioStreamInfo {
                index: 1,
                sample_rate: 48000,
                channels: 2,
                codec: "pcm".into(),
                bit_rate: None,
                title: Some("Microphone".into()),
            },
            AudioStreamInfo {
                index: 2,
                sample_rate: 48000,
                channels: 2,
                codec: "pcm".into(),
                bit_rate: None,
                title: Some("System audio".into()),
            },
        ],
    }
}
fn project() -> Project {
    let mut p = Project::default();
    p.media.push(MediaItem {
        id: MediaId(1),
        path: "old.mkv".into(),
        name: "Old".into(),
        info: info(),
        cursor: Some("old.cursor".into()),
        provenance: None,
    });
    let mut c = Clip::new(
        t(1.0),
        t(3.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: Some(2),
        },
        t(2.0),
        Some(t(12.0)),
    );
    c.speed = Speed::from_factor(2.0);
    c.transform.opacity.value = 0.4;
    c.effects.shadow = Some(Default::default());
    p.timeline.insert_clip(0, c).unwrap();
    p.timeline
        .captions
        .add(t(1.0), t(2.0), "Keep captions".into());
    p
}
#[test]
fn replaces_roles_recursively_preserving_edits_and_group_clocks() {
    let mut p = project();
    let child = p.timeline.clone();
    p.timeline.tracks[0].clips.clear();
    let group = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                t(7.0),
                t(2.0),
                ClipSource::Group(Box::new(Group::new(child))),
                t(1.0),
                Some(t(10.0)),
            ),
        )
        .unwrap();
    let wrapper = p.timeline.clip(group).unwrap().clone();
    let before = p.timeline.at_path(&[group]).unwrap().tracks[0].clips[0].clone();
    let mut replacement = info();
    replacement.video[0].index = 9;
    replacement.audio.swap(0, 1);
    replacement.audio[0].index = 4;
    replacement.audio[1].index = 6;
    replacement.duration = t(15.0);
    p.replace_media(
        MediaId(1),
        "new.mkv".into(),
        replacement,
        CursorPolicy::Keep,
    )
    .unwrap();
    let mut expected = before;
    expected.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(9),
        audio_stream: Some(4),
    };
    expected.source_len = Some(t(15.0));
    assert_eq!(
        &expected,
        &p.timeline.at_path(&[group]).unwrap().tracks[0].clips[0]
    );
    assert_eq!(p.timeline.clip(group).unwrap().source_in, wrapper.source_in);
    assert_eq!(p.timeline.clip(group).unwrap().duration, wrapper.duration);
    assert_eq!(p.media[0].cursor, Some("old.cursor".into()));
    assert_eq!(p.timeline.captions.cues[0].text, "Keep captions");
}
#[test]
fn short_and_incompatible_replacements_are_atomic() {
    let mut p = project();
    let before = p.clone();
    let mut short = info();
    short.duration = t(7.0);
    assert_eq!(
        p.replace_media(MediaId(1), "short.mkv".into(), short, CursorPolicy::Remove),
        Err(MediaReplacementError::TooShort)
    );
    assert_eq!(p, before);
    let mut missing = info();
    missing.audio.clear();
    assert_eq!(
        p.replace_media(
            MediaId(1),
            "silent.mkv".into(),
            missing,
            CursorPolicy::Remove
        ),
        Err(MediaReplacementError::MissingStream)
    );
    assert_eq!(p, before);
}
#[test]
fn unnamed_streams_use_ordinal_and_cursor_policy_is_explicit() {
    let mut p = project();
    p.media[0]
        .info
        .audio
        .iter_mut()
        .for_each(|s| s.title = None);
    let mut replacement = info();
    replacement.audio.iter_mut().enumerate().for_each(|(i, s)| {
        s.title = None;
        s.index = i + 7;
    });
    p.replace_media(
        MediaId(1),
        "new.mkv".into(),
        replacement.clone(),
        CursorPolicy::Replace("new.cursor".into()),
    )
    .unwrap();
    assert_eq!(p.media[0].cursor, Some("new.cursor".into()));
    assert!(matches!(
        p.timeline.tracks[0].clips[0].source,
        ClipSource::Media {
            audio_stream: Some(8),
            ..
        }
    ));
    p.replace_media(
        MediaId(1),
        "again.mkv".into(),
        replacement,
        CursorPolicy::Remove,
    )
    .unwrap();
    assert!(p.media[0].cursor.is_none());
}
#[test]
fn reordered_mixed_case_recording_roles_keep_the_cursor_on_the_screen() {
    let mut project = project();
    let mut camera = project.media[0].info.video[0].clone();
    camera.index = 5;
    camera.title = Some("Webcam".into());
    project.media[0].info.video.push(camera);
    let mut new = project.media[0].info.clone();
    new.video.swap(0, 1);
    new.video[0].title = Some("  WEBCAM ".into());
    new.video[1].title = Some("screen ".into());
    new.video[1].index = 6;
    let cursor = project.media[0].cursor.clone().unwrap();
    project
        .replace_media(MediaId(1), "relocated.mkv".into(), new, CursorPolicy::Keep)
        .unwrap();
    let reopened = Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
    let clip = &reopened.timeline.tracks[0].clips[0];
    assert_eq!(reopened.cursor_path(clip), Some(cursor.as_path()));
    assert!(reopened.media[0].cursor_for_video(5).is_none());
    let mut camera_only = reopened.media[0].clone();
    camera_only.info.video.truncate(1);
    assert!(camera_only.cursor_for_video(5).is_none());
}

#[test]
fn frozen_frame_and_matte_source_bounds_are_checked() {
    use ct_model::matte::{Matte, MatteMode, MatteSource};
    let mut p = project();
    p.timeline.tracks[0].clips[0].effects.freeze = Some(ct_model::effects::FreezeRegion {
        frame: t(10.0),
        ..Default::default()
    });
    let mut replacement = info();
    replacement.duration = t(9.0);
    let before = p.clone();
    assert_eq!(
        p.replace_media(
            MediaId(1),
            "short.mkv".into(),
            replacement.clone(),
            CursorPolicy::Keep
        ),
        Err(MediaReplacementError::TooShort)
    );
    assert_eq!(p, before);
    let c = &mut p.timeline.tracks[0].clips[0];
    c.source = ClipSource::Color([255; 4]);
    c.source_len = None;
    c.effects.freeze = None;
    c.effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(1)),
        mode: MatteMode::Luma,
    });
    c.duration = t(5.0);
    assert_eq!(
        p.replace_media(
            MediaId(1),
            "short.mkv".into(),
            replacement,
            CursorPolicy::Keep
        ),
        Err(MediaReplacementError::TooShort)
    );
}

#[test]
fn frozen_source_at_end_and_media_kind_changes_are_rejected() {
    let mut p = project();
    let c = &mut p.timeline.tracks[0].clips[0];
    c.speed = Speed::STILL;
    c.source_in = t(8.0);
    let mut shorter = info();
    shorter.duration = t(8.0);
    assert_eq!(
        p.replace_media(MediaId(1), "short.mkv".into(), shorter, CursorPolicy::Keep),
        Err(MediaReplacementError::TooShort)
    );
    let mut image = info();
    image.is_still_image = true;
    image.duration = Time::ZERO;
    assert_eq!(
        p.replace_media(MediaId(1), "image.png".into(), image, CursorPolicy::Keep),
        Err(MediaReplacementError::Incompatible)
    );
}

#[test]
fn image_replacement_allows_arbitrary_edit_length_without_schema_change() {
    let mut p = project();
    p.media[0].info.is_still_image = true;
    p.media[0].info.duration = Time::ZERO;
    let c = &mut p.timeline.tracks[0].clips[0];
    c.duration = t(3600.0);
    c.source_len = None;
    c.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    let mut replacement = p.media[0].info.clone();
    replacement.video[0].width = 2000;
    let before = p.required_version();
    p.replace_media(
        MediaId(1),
        "large.png".into(),
        replacement,
        CursorPolicy::Remove,
    )
    .unwrap();
    assert_eq!(p.timeline.tracks[0].clips[0].duration, t(3600.0));
    assert_eq!(p.required_version(), before);
}

#[test]
fn matte_preserves_primary_role_after_stream_reordering() {
    use ct_model::matte::{Matte, MatteMode, MatteSource};
    let mut p = project();
    p.timeline.tracks[0].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(1)),
        mode: MatteMode::Alpha,
    });
    let mut webcam = p.media[0].info.video[0].clone();
    webcam.index = 3;
    webcam.title = Some("Webcam".into());
    p.media[0].info.video.push(webcam);
    let mut replacement = p.media[0].info.clone();
    replacement.video.swap(0, 1);
    p.replace_media(
        MediaId(1),
        "reordered.mkv".into(),
        replacement,
        CursorPolicy::Keep,
    )
    .unwrap();
    assert_eq!(p.media[0].info.video[0].title.as_deref(), Some("Screen"));
}

#[test]
fn matte_that_already_holds_its_last_frame_accepts_equal_length_replacement() {
    use ct_model::matte::{Matte, MatteMode, MatteSource};
    let mut p = project();
    let clip = &mut p.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Color([255; 4]);
    clip.source_in = t(20.0);
    clip.source_len = None;
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(1)),
        mode: MatteMode::Luma,
    });
    p.replace_media(MediaId(1), "equal.mkv".into(), info(), CursorPolicy::Keep)
        .unwrap();
    let before = p.clone();
    let mut shorter = info();
    shorter.duration = t(11.0);
    assert_eq!(
        p.replace_media(MediaId(1), "short.mkv".into(), shorter, CursorPolicy::Keep),
        Err(MediaReplacementError::TooShort)
    );
    assert_eq!(p, before);
}

// The loader admits the exact source endpoint. Replacement must cap its wide
// outgoing handle before comparing with the replacement length.
fn admitted_terminal_handle_project(matte: bool) -> Project {
    use ct_model::matte::{Matte, MatteMode, MatteSource};
    use ct_model::transition::{Transition, TransitionKind};

    let mut p = project();
    let clip = &mut p.timeline.tracks[0].clips[0];
    clip.start = Time::ZERO;
    clip.duration = Time::from_millis(2_000);
    clip.speed = Speed::NORMAL;
    clip.source_in = Time(9_223_372_035_443_575_807);
    clip.transitions.end = Some(Transition {
        kind: TransitionKind::Fade,
        duration: Time::from_millis(1_000),
        easing: None,
    });
    if matte {
        // An ordinary 12-second matte already holds its last frame under this
        // receiver. Its source length is independent of the receiver's clock.
        clip.source = ClipSource::Color([255; 4]);
        clip.source_len = None;
        clip.effects.matte = Some(Matte {
            source: MatteSource::Media(MediaId(1)),
            mode: MatteMode::Luma,
        });
        assert_eq!(p.media[0].info.duration, Time::from_millis(12_000));
    } else {
        clip.source_len = Some(Time::MAX);
        p.media[0].info.duration = Time::MAX;
    }
    assert_eq!(p.timeline.tracks[0].clips[0].source_out(), Time::MAX);
    p.timeline.validate().unwrap();
    let json = p.to_json(None).unwrap();
    let loaded = Project::from_json(&json, None).unwrap();
    loaded.timeline.validate().unwrap();
    assert_eq!(
        loaded.timeline, p.timeline,
        "loading must not repair the fixture"
    );
    assert_eq!(loaded.media, p.media);
    loaded
}

fn terminal_handle_equal_replacement(matte: bool) {
    let mut p = admitted_terminal_handle_project(matte);
    let before = p.clone();
    let replacement = p.media[0].info.clone();
    p.replace_media(
        MediaId(1),
        "equal-clock.mkv".into(),
        replacement,
        CursorPolicy::Keep,
    )
    .unwrap();
    assert_eq!(p.timeline, before.timeline);
    assert_eq!(p.media[0].id, before.media[0].id);
    assert_eq!(p.media[0].info, before.media[0].info);
    assert_eq!(p.media[0].cursor, before.media[0].cursor);
    assert_eq!(p.media[0].path, std::path::PathBuf::from("equal-clock.mkv"));
    assert_eq!(p.media[0].name, "equal-clock.mkv");
    p.timeline.validate().unwrap();
}

fn terminal_handle_short_replacement(matte: bool) {
    let mut p = admitted_terminal_handle_project(matte);
    let before = p.clone();
    let mut replacement = p.media[0].info.clone();
    replacement.duration = if matte {
        Time::from_millis(11_000)
    } else {
        // MAX minus half a second: still after source_in, but before the
        // already-required source end, independently of the outgoing handle.
        Time(9_223_372_036_501_975_807)
    };
    assert_eq!(
        p.replace_media(
            MediaId(1),
            "short-clock.mkv".into(),
            replacement,
            CursorPolicy::Remove,
        ),
        Err(MediaReplacementError::TooShort),
    );
    assert_eq!(p, before, "refusal must preserve the entire project");
}

#[test]
fn terminal_source_handle_accepts_equal_replacement() {
    terminal_handle_equal_replacement(false);
}

#[test]
fn terminal_source_handle_refuses_short_replacement_atomically() {
    terminal_handle_short_replacement(false);
}

#[test]
fn terminal_matte_receiver_accepts_equal_ordinary_source() {
    terminal_handle_equal_replacement(true);
}

#[test]
fn terminal_matte_receiver_refuses_short_ordinary_source_atomically() {
    terminal_handle_short_replacement(true);
}
