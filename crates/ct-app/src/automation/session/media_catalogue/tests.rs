//! Saved metadata only. The separate C/Root case owns actual approval/import/MCP.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{
    Clip, ClipSource, Group, MediaId, MediaInfo, MediaItem, Project, Time, Timeline,
    media::{AudioStreamInfo, VideoStreamInfo},
};
use serde_json::json;

fn page(reply: &Reply) -> &MediaInspection {
    let Outcome::MediaInspection { inspection } = reply.result.as_ref().unwrap() else {
        panic!("bounded root-media inspection expected")
    };
    inspection
}
fn request(session: &Session, app: &EditorApp, sequence: u64, offset: u64, limit: u32) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::InspectMedia {
            offset: U64(offset),
            limit,
        },
    }
}
fn read(session: &mut Session, app: &mut EditorApp, ctx: &Context, request: Request) -> Reply {
    let project = app.root_project().clone();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
        app.doc.editor.path().to_vec(),
    );
    let reply = session.dispatch(app, ctx, request);
    assert_eq!(app.root_project(), &project);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range,
            app.doc.editor.path().to_vec()
        ),
        ui
    );
    reply
}
fn video(index: usize) -> VideoStreamInfo {
    VideoStreamInfo {
        index,
        width: 1920,
        height: 1080,
        frame_rate: Some(ct_model::FrameRate { num: 0, den: 0 }),
        codec: "codec-secret".into(),
        pixel_format: "pixels-secret".into(),
        rotation: 90,
        bit_rate: None,
        title: Some("title-secret".into()),
    }
}
fn audio(index: usize) -> AudioStreamInfo {
    AudioStreamInfo {
        index,
        sample_rate: 0,
        channels: 0,
        codec: "codec-secret".into(),
        bit_rate: None,
        title: Some("title-secret".into()),
    }
}

#[test]
fn media_catalogue_required_dto_and_root_busy_locked_pages_are_literal_and_read_only() {
    let wire = json!({"command":"inspect_media","offset":"18446744073709551615","limit":64});
    let command: Command = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(command).unwrap(), wire);
    for bad in [
        json!({"command":"inspect_media","limit":1}),
        json!({"command":"inspect_media","offset":"0"}),
        json!({"command":"inspect_media","offset":0,"limit":1}),
        json!({"command":"inspect_media","offset":"00","limit":1}),
        json!({"command":"inspect_media","offset":"0","limit":1,"path":"forbidden"}),
    ] {
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|name| name == "inspect_media")
    );
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    for index in 0..4 {
        let mut info = MediaInfo {
            duration: Time(-17),
            container: "container-secret".into(),
            video: Vec::new(),
            audio: Vec::new(),
            file_size: 999,
            is_still_image: false,
        };
        match index {
            0 => {
                info.video = vec![video(7), video(3)];
                info.audio = vec![audio(9), audio(2)];
            }
            1 => {
                info.duration = Time::ZERO;
                info.audio = vec![audio(12)];
            }
            2 => {
                info.duration = Time::ZERO;
                info.is_still_image = true;
                let mut v = video(11);
                v.frame_rate = None;
                info.video = vec![v];
            }
            _ => {}
        }
        project.media.push(MediaItem {
            id: MediaId(u64::MAX - index),
            path: format!("never-open/path-secret-{index}.media").into(),
            name: if index == 0 {
                "界".repeat(342) + "x"
            } else {
                format!("Literal <media>{index}")
            },
            info,
            cursor: Some("never-open/cursor-secret.jsonl".into()),
            provenance: None,
        });
    }
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    project.timeline.tracks[0].locked = true;
    app.doc = Document::new(project, None);
    let mut session = Session::new(&app, "root-media-catalogue-test".into()).unwrap();
    let stale_root = request(&session, &app, 1, 0, 2);
    assert!(app.doc.editor.focus(vec![group]));
    app.reopen_live_edit(None, "Read cannot finish human typing");
    assert_eq!(
        read(&mut session, &mut app, &ctx, stale_root)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let first_request = request(&session, &app, 2, 0, 2);
    let first = read(&mut session, &mut app, &ctx, first_request.clone());
    let rows = &page(&first).media;
    assert_eq!(page(&first).document.focus, vec![U64(group.0)]);
    assert_eq!(page(&first).media_count, U64(4));
    assert_eq!(page(&first).next_offset, Some(U64(2)));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, U64(u64::MAX));
    assert_eq!(rows[0].name, "界".repeat(341));
    assert!(rows[0].name_truncated);
    assert_eq!(rows[0].duration, I64(-17));
    assert_eq!(rows[0].kind.as_ref(), Some(&MediaCatalogueKind::Video));
    assert_eq!((rows[0].video_count, rows[0].audio_count), (U64(2), U64(2)));
    let v = rows[0].first_video.as_ref().unwrap();
    assert_eq!(
        (v.index, v.width, v.height, v.rotation),
        (U64(7), U64(1920), U64(1080), 90)
    );
    assert_eq!(
        v.frame_rate.as_ref(),
        Some(&FrameRateInfo {
            num: U64(0),
            den: U64(0)
        })
    );
    let a = rows[0].first_audio.as_ref().unwrap();
    assert_eq!(
        (a.index, a.sample_rate, a.channels),
        (U64(9), U64(0), U64(0)),
        "first saved GLOBAL indices, not minimum or ordinal"
    );
    assert!(
        !rows[0].ready && !rows[0].current_import,
        "saved metadata alone creates no Ready entry or actual import snapshot"
    );
    assert_eq!(rows[1].duration, I64(0));
    assert_eq!(rows[1].kind.as_ref(), Some(&MediaCatalogueKind::Audio));
    assert_eq!(rows[1].first_video, MediaNullable::None);
    let encoded = serde_json::to_string(&first).unwrap();
    for secret in [
        "path-secret",
        "cursor-secret",
        "codec-secret",
        "pixels-secret",
        "title-secret",
        "container-secret",
    ] {
        assert!(!encoded.contains(secret));
    }
    let row = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(
        serde_json::from_value::<MediaCatalogueItem>(row.clone()).unwrap(),
        rows[0]
    );
    for required in [
        "kind",
        "first_video",
        "first_audio",
        "ready",
        "current_import",
    ] {
        let mut bad = row.clone();
        bad.as_object_mut().unwrap().remove(required);
        assert!(
            serde_json::from_value::<MediaCatalogueItem>(bad).is_err(),
            "missing{required} cannot mean absent metadata/permission"
        );
    }
    let mut bad_video = serde_json::to_value(v).unwrap();
    bad_video.as_object_mut().unwrap().remove("frame_rate");
    assert!(serde_json::from_value::<MediaVideoSummary>(bad_video).is_err());
    assert_eq!(read(&mut session, &mut app, &ctx, first_request), first);
    let req = request(&session, &app, 3, 2, 2);
    let tail = read(&mut session, &mut app, &ctx, req);
    assert_eq!(page(&tail).media.len(), 2);
    assert_eq!(
        page(&tail).media[0].kind.as_ref(),
        Some(&MediaCatalogueKind::Image)
    );
    assert!(page(&tail).media[0].is_still_image);
    assert_eq!(
        page(&tail).media[0]
            .first_video
            .as_ref()
            .unwrap()
            .frame_rate,
        MediaNullable::None
    );
    assert_eq!(page(&tail).media[1].kind, MediaNullable::None);
    assert_eq!(page(&tail).next_offset, None);
    let req = request(&session, &app, 4, u64::MAX, 64);
    let empty = read(&mut session, &mut app, &ctx, req);
    assert!(page(&empty).media.is_empty());
    assert_eq!(page(&empty).media_count, U64(4));
    for limit in [0, 65] {
        assert_eq!(
            request(&session, &app, 5, 0, limit)
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let mut absent = request(&session, &app, 5, 0, 1);
    absent.document = None;
    assert_eq!(
        read(&mut session, &mut app, &ctx, absent)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert!(app.has_open_live_edit());
    app.finish_live_edit(); // Explicit generated fixture teardown, never a read.
}
