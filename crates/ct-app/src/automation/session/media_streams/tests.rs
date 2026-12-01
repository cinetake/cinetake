//! Literal saved metadata only; C/Root owns the one authenticated placement route.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipSource, Group, MediaId, MediaInfo, MediaItem, Project, Time, Timeline};
use serde_json::json;

fn request(
    session: &Session,
    app: &EditorApp,
    sequence: u64,
    media: u64,
    offset: u64,
    limit: u32,
) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::InspectMediaStreams {
            media: U64(media),
            offset: U64(offset),
            limit,
        },
    }
}
fn page(reply: &Reply) -> &MediaStreamsInspection {
    let Outcome::MediaStreamsInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("saved stream page expected")
    };
    inspection
}
fn read(session: &mut Session, app: &mut EditorApp, ctx: &Context, req: Request) -> Reply {
    let original = app.root_project().clone();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let ui = (
        app.state.selection.clone(),
        app.state.timeline.captions.selected,
        app.state.playhead,
        app.state.timeline.range,
        app.doc.editor.path().to_vec(),
        app.has_open_live_edit(),
    );
    let reply = session.dispatch(app, ctx, req);
    assert_eq!(app.root_project(), &original);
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
            app.state.timeline.captions.selected,
            app.state.playhead,
            app.state.timeline.range,
            app.doc.editor.path().to_vec(),
            app.has_open_live_edit()
        ),
        ui
    );
    reply
}

#[test]
fn media_streams_required_wire_raw_global_pages_busy_focus_retry_and_failures_are_read_only() {
    let wire = json!({"command":"inspect_media_streams","media":"18446744073709551615","offset":"0","limit":64});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Command>(wire.clone()).unwrap()).unwrap(),
        wire
    );
    for key in ["media", "offset", "limit"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    for value in [
        json!(0),
        json!("00"),
        json!("+1"),
        json!("-1"),
        json!("1.5"),
        json!("18446744073709551616"),
    ] {
        for key in ["media", "offset"] {
            let mut bad = wire.clone();
            bad[key] = value.clone();
            assert!(serde_json::from_value::<Command>(bad).is_err());
        }
    }
    let mut extra = wire;
    extra["path"] = json!("not a path endpoint");
    assert!(serde_json::from_value::<Command>(extra).is_err());
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|tag| tag == "inspect_media_streams")
    );

    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let video = |index, title, frame_rate| VideoStreamInfo {
        index,
        width: 0,
        height: u32::MAX,
        frame_rate,
        codec: "secret-codec".into(),
        pixel_format: "secret-pixels".into(),
        rotation: -450,
        bit_rate: Some(1),
        title,
    };
    project.media.push(MediaItem {
        id: MediaId(77),
        path: "never-open-secret-source.media".into(),
        name: "Not exposed catalogue name".into(),
        cursor: Some("never-open-secret-cursor.jsonl".into()),
        info: MediaInfo {
            duration: Time(-1),
            container: "secret-container".into(),
            file_size: 0,
            is_still_image: false,
            video: vec![
                video(
                    7,
                    Some("界".repeat(342) + "x"),
                    Some(ct_model::FrameRate { num: 0, den: 0 }),
                ),
                video(3, None, None),
            ],
            audio: (0..65)
                .map(|n| AudioStreamInfo {
                    index: if n == 0 {
                        9
                    } else if n == 1 {
                        2
                    } else {
                        n + 200
                    },
                    sample_rate: 0,
                    channels: 0,
                    codec: "secret-codec".into(),
                    bit_rate: None,
                    title: (n == 0).then(|| "<literal>&title".into()),
                })
                .collect(),
        },
        provenance: None,
    });
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(Timeline::with_tracks(1)))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    project.timeline.tracks[0].locked = true;
    app.doc = Document::new(project, None);
    let mut session = Session::new(&app, "media-streams-read-test".into()).unwrap();
    let stale = request(&session, &app, 1, 77, 0, 64);
    assert!(app.doc.editor.focus(vec![group]));
    app.reopen_live_edit(None, "Read keeps typing owned");
    assert_eq!(
        read(&mut session, &mut app, &ctx, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let req = request(&session, &app, 2, 77, 0, 64);
    let first = read(&mut session, &mut app, &ctx, req.clone());
    let inspection = page(&first);
    assert_eq!(inspection.document.focus, vec![U64(group.0)]);
    assert_eq!(
        (
            inspection.media,
            inspection.stream_count,
            inspection.next_offset
        ),
        (U64(77), U64(67), Some(U64(64)))
    );
    assert_eq!(inspection.streams.len(), 64);
    assert_eq!(
        inspection.streams[0],
        MediaStreamInfo::Video {
            index: U64(7),
            width: U64(0),
            height: U64(u64::from(u32::MAX)),
            rotation: -450,
            frame_rate: MediaNullable::Value(FrameRateInfo {
                num: U64(0),
                den: U64(0)
            }),
            title: MediaNullable::Value("界".repeat(341)),
            title_truncated: true,
        }
    );
    assert_eq!(
        inspection.streams[1],
        MediaStreamInfo::Video {
            index: U64(3),
            width: U64(0),
            height: U64(u64::from(u32::MAX)),
            rotation: -450,
            frame_rate: MediaNullable::None,
            title: MediaNullable::None,
            title_truncated: false,
        }
    );
    assert_eq!(
        inspection.streams[2],
        MediaStreamInfo::Audio {
            index: U64(9),
            sample_rate: U64(0),
            channels: U64(0),
            title: MediaNullable::Value("<literal>&title".into()),
            title_truncated: false,
        }
    );
    assert!(matches!(
        inspection.streams[3],
        MediaStreamInfo::Audio { index: U64(2), .. }
    ));
    for row in &inspection.streams[..3] {
        let wire = serde_json::to_value(row).unwrap();
        assert_eq!(
            serde_json::from_value::<MediaStreamInfo>(wire.clone()).unwrap(),
            *row
        );
        for key in ["kind", "index", "title", "title_truncated"] {
            let mut bad = wire.clone();
            bad.as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<MediaStreamInfo>(bad).is_err());
        }
        let mut extra = wire;
        extra["codec"] = json!("unsupported");
        assert!(serde_json::from_value::<MediaStreamInfo>(extra).is_err());
    }
    let mut missing_fps = serde_json::to_value(&inspection.streams[0]).unwrap();
    missing_fps.as_object_mut().unwrap().remove("frame_rate");
    assert!(serde_json::from_value::<MediaStreamInfo>(missing_fps).is_err());
    let encoded = serde_json::to_string(&first).unwrap();
    for secret in [
        "secret-source",
        "secret-cursor",
        "secret-codec",
        "secret-pixels",
        "secret-container",
        "Not exposed",
    ] {
        assert!(!encoded.contains(secret));
    }
    assert_eq!(read(&mut session, &mut app, &ctx, req), first);
    let req = request(&session, &app, 3, 77, 64, 64);
    let tail = read(&mut session, &mut app, &ctx, req);
    assert_eq!(page(&tail).streams.len(), 3);
    assert_eq!(page(&tail).next_offset, None);
    assert!(matches!(
        page(&tail).streams[2],
        MediaStreamInfo::Audio {
            index: U64(264),
            ..
        }
    ));
    let req = request(&session, &app, 4, 77, u64::MAX, 64);
    let empty = read(&mut session, &mut app, &ctx, req);
    assert!(page(&empty).streams.is_empty());
    assert_eq!(page(&empty).stream_count, U64(67));
    assert_eq!(page(&empty).next_offset, None);
    let req = request(&session, &app, 5, 78, 0, 1);
    assert_eq!(
        read(&mut session, &mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    let mut absent_ref = request(&session, &app, 6, 77, 0, 1);
    absent_ref.document = None;
    assert_eq!(
        read(&mut session, &mut app, &ctx, absent_ref)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    for limit in [0, 65] {
        assert_eq!(
            request(&session, &app, 7, 77, 0, limit)
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    app.doc
        .editor
        .apply_root_untracked(|p| p.media.push(p.media[0].clone()));
    let req = request(&session, &app, 7, 77, 0, 1);
    assert_eq!(
        read(&mut session, &mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert!(app.has_open_live_edit());
    app.finish_live_edit(); // Explicit generated teardown, not an inspection side effect.
}
