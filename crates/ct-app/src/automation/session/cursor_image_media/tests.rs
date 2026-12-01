//! Metadata-only admission does not manufacture successful-import provenance.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{
    AudioStreamInfo, Clip, ClipSource, FrameRate, MediaInfo, Time, Timeline, VideoStreamInfo,
    cursor_edit::CursorPointEdit,
};
fn image() -> MediaItem {
    MediaItem {
        id: MediaId(7),
        path: "declared-green.BMP".into(),
        name: "Declared only".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::ZERO,
            container: "declared".into(),
            video: vec![VideoStreamInfo {
                index: 7,
                width: 4,
                height: 4,
                frame_rate: None,
                codec: "unverified".into(),
                pixel_format: "unverified".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![],
            file_size: 102,
            is_still_image: true,
        },
        provenance: None,
    }
}
fn fixture() -> (Project, ClipId) {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(2);
    let mut screen = image();
    screen.id = MediaId(901);
    screen.path = "absent-screen.mkv".into();
    screen.cursor = Some("absent-declared.ctcursor".into());
    screen.info.is_still_image = false;
    screen.info.duration = Time::from_millis(3000);
    screen.info.video[0].index = 3;
    screen.info.video[0].width = 64;
    screen.info.video[0].height = 64;
    screen.info.video[0].title = Some(ct_model::media::stream_title::SCREEN.into());
    project.media.push(screen);
    project.media.push(image());
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(901),
            video_stream: Some(3),
            audio_stream: None,
        },
        Time(7),
        Some(Time::from_millis(3000)),
    );
    clip.cursor.smoothing = -0.0;
    clip.cursor.path.points.push(CursorPointEdit {
        time: Time(17),
        position: Some([0.25, 0.5]),
    });
    clip.audio.volume.set_at(Time(19), 0.25, true);
    let id = project.timeline.insert_clip(0, clip.clone()).unwrap();
    let partner = project.timeline.insert_clip(1, clip).unwrap();
    project.timeline.link_clips(&[id, partner]).unwrap();
    project.timeline.tracks[1].locked = true;
    (project, id)
}
#[test]
fn cursor_image_metadata_boundaries_provenance_recovery_zero_bits_and_only_target_slot() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let item = image();
    assert!(eligible(&item));
    for suffix in ["png", "WEBP", "bmp", "JPG", "jpeg", "tif", "TIFF"] {
        let mut accepted = item.clone();
        accepted.path = format!("not-opened.{suffix}").into();
        assert!(eligible(&accepted));
    }
    let mut boundary = item.clone();
    boundary.info.file_size = 32 * 1024 * 1024;
    boundary.info.video[0].width = 4096;
    boundary.info.video[0].height = 4096;
    assert!(eligible(&boundary));
    boundary.info.video[0].width = 4097;
    assert!(!eligible(&boundary));
    for reason in 0..13 {
        let mut invalid = item.clone();
        match reason {
            0 => invalid.info.file_size = 0,
            1 => invalid.info.file_size = 32 * 1024 * 1024 + 1,
            2 => invalid.info.is_still_image = false,
            3 => invalid.info.video.clear(),
            4 => invalid.info.video.push(invalid.info.video[0].clone()),
            5 => invalid.info.video[0].width = 0,
            6 => invalid.info.video[0].height = 0,
            7 => invalid.info.video[0].frame_rate = Some(FrameRate { num: 0, den: 1 }),
            8 => invalid.info.video[0].frame_rate = Some(FrameRate { num: 1, den: 0 }),
            9 => invalid.cursor = Some("unopened.ctcursor".into()),
            10 => invalid.info.audio.push(AudioStreamInfo {
                index: 8,
                sample_rate: 48000,
                channels: 2,
                codec: "unverified".into(),
                bit_rate: None,
                title: None,
            }),
            11 => invalid.path = "unopened.gif".into(),
            _ => {
                invalid.info.video[0].width = u32::MAX;
                invalid.info.video[0].height = u32::MAX;
            }
        }
        assert!(!eligible(&invalid));
    }
    let (mut project, id) = fixture();
    project.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
        path: "old-unopened.png".into(),
        hotspot: [-0.0, 0.75],
    });
    let original = project.clone();
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
        path: item.path.clone(),
        hotspot: [-0.0, 0.0],
    });
    apply_source(&mut project, &item, id).unwrap();
    assert_eq!(project, expected);
    let Some(CursorReplacement::Custom { hotspot, .. }) =
        &project.timeline.tracks[0].clips[0].cursor.replacement
    else {
        panic!("custom")
    };
    assert_eq!(hotspot[0].to_bits(), (-0.0_f32).to_bits());
    assert_eq!(hotspot[1].to_bits(), 0.0_f32.to_bits());
    assert!(same(
        project.timeline.tracks[0].clips[0]
            .cursor
            .replacement
            .as_ref(),
        &item
    ));
    for reason in 0..5 {
        let mut actual = original.clone();
        match reason {
            0 => actual.timeline.tracks[0].locked = true,
            1 => actual.timeline.tracks[1].clips[0].id = id,
            2 => actual.media.push(item.clone()),
            3 => {
                actual
                    .media
                    .iter_mut()
                    .find(|saved| saved.id == item.id)
                    .unwrap()
                    .info
                    .file_size += 1
            }
            _ => {
                actual
                    .media
                    .iter_mut()
                    .find(|saved| saved.id == MediaId(901))
                    .unwrap()
                    .cursor = None
            }
        };
        let before = actual.clone();
        assert!(apply_source(&mut actual, &item, id).is_err());
        assert_eq!(actual, before);
    }
    project.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
        path: "".into(),
        hotspot: [f32::NAN, f32::INFINITY],
    });
    apply_source(&mut project, &item, id).unwrap();
    assert!(same(
        project.timeline.tracks[0].clips[0]
            .cursor
            .replacement
            .as_ref(),
        &item
    ));
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    let mut session = Session::new(&app, "cursor-image-authority-test".into()).unwrap();
    let reference = session.document_ref(&app);
    let before = app.root_project().clone();
    let reply = session.dispatch(
        &mut app,
        &ctx,
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: Some(reference),
            command: Command::CursorImageFromMedia {
                clip: U64(id.0),
                media: U64(item.id.0),
            },
        },
    );
    assert_eq!(
        reply.result.unwrap_err().code,
        Code::NotFound,
        "loaded/probed-only catalogue metadata is not native import authority, even for an equal custom replacement"
    );
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
}
