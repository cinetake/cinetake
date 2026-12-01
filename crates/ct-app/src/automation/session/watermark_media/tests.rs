//! Pure metadata/transaction mechanics do not manufacture successful-import authority.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{
    AudioStreamInfo, FrameRate, MediaInfo, Time, Timeline, VideoStreamInfo, project::Anchor,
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
#[test]
fn watermark_media_requires_import_authority_and_preserves_source_and_custom_watermark_transaction()
{
    if crate::isolated_ui_test::run() {
        return;
    }
    let source = item();
    assert!(eligible(&source));
    for reason in 0..8 {
        let mut invalid = source.clone();
        match reason {
            0 => invalid.info.is_still_image = false,
            1 => invalid.info.video.clear(),
            2 => invalid.info.video.push(invalid.info.video[0].clone()),
            3 => invalid.info.video[0].width = 0,
            4 => invalid.info.video[0].height = 0,
            5 => invalid.info.video[0].frame_rate = Some(FrameRate { num: 1, den: 0 }),
            6 => invalid.cursor = Some("unopened-log".into()),
            7 => invalid.info.audio.push(AudioStreamInfo {
                index: 8,
                sample_rate: 48000,
                channels: 2,
                codec: "declared".into(),
                bit_rate: None,
                title: None,
            }),
            _ => unreachable!(),
        }
        assert!(!eligible(&invalid));
    }
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(2);
    project.media.push(source.clone());
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project.clone(), None);
    let mut session = Session::new(&app, "watermark-source-authority-test".into()).unwrap();
    let reference = session.document_ref(&app);
    let before = app.root_project().clone();
    let reply = session.dispatch(
        &mut app,
        &ctx,
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: Some(reference),
            command: Command::WatermarkFromMedia { media: U64(7) },
        },
    );
    assert_eq!(
        reply.result.unwrap_err().code,
        Code::NotFound,
        "saved/probed-only metadata is never an import receipt"
    );
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
    // Exercise the private transaction helper, not the production authority gate.
    apply_source(&mut project, &source).unwrap();
    assert_eq!(
        project.settings.watermark,
        Some(Watermark {
            path: source.path.clone(),
            ..Watermark::default()
        })
    );
    project.settings.watermark = Some(Watermark {
        enabled: false,
        path: "old-declared.bmp".into(),
        anchor: Anchor::Center,
        size: f32::from_bits(0x7fc01234),
        opacity: -0.0,
        margin: -7.25,
    });
    let mut expected = project.clone();
    expected.settings.watermark.as_mut().unwrap().path = source.path.clone();
    apply_source(&mut project, &source).unwrap();
    assert_eq!(
        serde_json::to_vec(&project).unwrap(),
        serde_json::to_vec(&expected).unwrap()
    );
    let wm = project.settings.watermark.as_ref().unwrap();
    assert_eq!(wm.size.to_bits(), 0x7fc01234);
    assert_eq!(wm.opacity.to_bits(), (-0.0_f32).to_bits());
    assert_eq!(project.media[0].info.video[0].index, 7);
    for reason in 0..4 {
        let mut actual = project.clone();
        match reason {
            0 => actual.timeline.tracks[1].locked = true,
            1 => actual.media.clear(),
            2 => actual.media.push(actual.media[0].clone()),
            _ => actual.media[0].info.file_size += 1,
        };
        let before = serde_json::to_vec(&actual).unwrap();
        assert!(apply_source(&mut actual, &source).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), before);
    }
    let mut renamed = source.clone();
    renamed.name = "Display-only rename".into();
    project.media[0] = renamed;
    assert!(current_source(&project, &source).is_ok());
}
