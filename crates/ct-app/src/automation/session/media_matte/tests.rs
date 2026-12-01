//! Declared metadata exercises validation without fabricating native-import receipts.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{
    AudioStreamInfo, Clip, ClipSource, Easing, FrameRate, MediaInfo, Timeline, VideoStreamInfo,
    timed_layout::{Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence},
};
fn item() -> MediaItem {
    MediaItem {
        id: MediaId(7),
        path: "declared-never-opened.bmp".into(),
        name: "Declared only".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::ZERO,
            container: "declared".into(),
            video: vec![VideoStreamInfo {
                index: 7,
                width: 16,
                height: 16,
                frame_rate: None,
                codec: "unverified".into(),
                pixel_format: "unverified".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![],
            file_size: 822,
            is_still_image: true,
        },
        provenance: None,
    }
}
#[test]
fn media_matte_metadata_authority_target_recipe_and_only_effect_transaction() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let source = item();
    assert!(eligible(&source));
    let mut video = source.clone();
    video.info.is_still_image = false;
    video.info.duration = Time::from_millis(2000);
    video.info.audio.push(AudioStreamInfo {
        index: 8,
        sample_rate: 48000,
        channels: 2,
        codec: "declared".into(),
        bit_rate: None,
        title: None,
    });
    assert!(eligible(&video), "audio may exist but is unused");
    for reason in 0..9 {
        let mut invalid = source.clone();
        match reason {
            0 => invalid.info.is_still_image = false,
            1 => invalid.info.video.clear(),
            2 => invalid.info.video.push(invalid.info.video[0].clone()),
            3 => invalid.info.video[0].width = 0,
            4 => invalid.info.video[0].height = 0,
            5 => invalid.info.video[0].frame_rate = Some(FrameRate { num: 1, den: 0 }),
            6 => invalid.cursor = Some("unopened-log".into()),
            7 => {
                invalid.info.is_still_image = false;
                invalid.info.duration = Time(-1);
            }
            8 => invalid.info.video[0].frame_rate = Some(FrameRate { num: 0, den: 1 }),
            _ => unreachable!(),
        }
        assert!(!eligible(&invalid));
    }
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(2);
    project.media.push(source.clone());
    let mut clip = Clip::new(
        Time(19),
        Time::from_millis(500),
        ClipSource::Media {
            media: source.id,
            video_stream: Some(7),
            audio_stream: Some(8),
        },
        Time(37),
        Some(Time::from_millis(2000)),
    );
    clip.transform.position.set_at(Time(17), [3.0, -4.0], true);
    clip.transform.rotation.value = -0.0;
    clip.audio.volume.set_at(Time(41), 0.5, true);
    clip.audio.fade_in = Time(101);
    clip.audio.keep_pitch = false;
    clip.timed_layout = Some(Recipe {
        role: Role::Screen,
        sequence: Sequence {
            duration: clip.duration,
            segments: vec![Segment {
                start: Time::ZERO,
                preset: Preset::PictureInPicture,
                transition: Time::ZERO,
                easing: Easing::Hold,
            }],
            options: Options::default(),
        },
        local_start: Time::ZERO,
        baseline: Channels::capture(&clip),
        expected: Channels::capture(&clip),
        guard: Guard::capture(&clip, [1920, 1080], [16, 16]).unwrap(),
    });
    let partner = project.timeline.insert_clip(1, clip.clone()).unwrap();
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.link_clips(&[id, partner]).unwrap();
    // Unrelated root tracks can be locked; only the receiver track is modified.
    project.timeline.tracks[1].locked = true;
    let original = project.clone();
    apply_source(&mut project, &source, id, ClipMatteMode::LumaInverted).unwrap();
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Media(source.id),
        mode: ct_model::matte::MatteMode::LumaInverted,
    });
    assert_eq!(project, expected);
    assert_eq!(project.media[0].info.video[0].index, 7);
    assert!(project.timeline.tracks[0].clips[0].timed_layout.is_some());
    for reason in 0..7 {
        let mut actual = project.clone();
        match reason {
            0 => actual.timeline.tracks[0].locked = true,
            1 => actual.media.clear(),
            2 => actual.media.push(actual.media[0].clone()),
            3 => actual.media[0].info.file_size += 1,
            4 => actual.timeline.tracks[0].clips[0].duration = Time::ZERO,
            5 => {
                let mut duplicate = actual.timeline.tracks[0].clips[0].clone();
                duplicate.start = Time::from_millis(1000);
                actual.timeline.tracks[1].clips.push(duplicate);
            }
            _ => {
                actual.timeline.tracks[0].clips[0].source = ClipSource::Media {
                    media: source.id,
                    video_stream: None,
                    audio_stream: Some(8),
                }
            }
        };
        let before = actual.clone();
        assert!(apply_source(&mut actual, &source, id, ClipMatteMode::Alpha).is_err());
        assert_eq!(actual, before);
    }
    assert!(target(&project, ClipId(999)).is_err());
    let mut renamed = source.clone();
    renamed.name = "Display-only rename".into();
    project.media[0] = renamed;
    assert!(super::source(&project, &item()).is_ok());
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    let mut session = Session::new(&app, "media-matte-source-authority-test".into()).unwrap();
    let reference = session.document_ref(&app);
    let before = app.root_project().clone();
    let reply = session.dispatch(
        &mut app,
        &ctx,
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: Some(reference),
            command: Command::MatteFromMedia {
                clip: U64(id.0),
                media: U64(7),
                matte_mode: ClipMatteMode::LumaInverted,
            },
        },
    );
    assert_eq!(
        reply.result.unwrap_err().code,
        Code::NotFound,
        "catalogue/probed-only metadata is never a successful import receipt, even on equal matte"
    );
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
}
