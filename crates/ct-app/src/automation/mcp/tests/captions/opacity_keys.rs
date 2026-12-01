//! Real authenticated Client/MCP key authoring, model samples and history/persistence.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64};
use ct_model::animation::Easing;
fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(f, replies))
}
fn inspect(sequence: u64) -> Request {
    let mut request = request(sequence);
    request.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    request
}
fn edit(sequence: u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    let mut request = request(sequence);
    request.document = Some(document.clone());
    request.command = Command::EditBatch { operations };
    request
}
fn upsert(clip: U64, time: Time, ppm: u64) -> Edit {
    Edit::UpsertClipOpacityKey {
        clip,
        time: I64(time.ticks()),
        opacity_ppm: U64(ppm),
    }
}
fn remove(clip: U64, time: Time) -> Edit {
    Edit::RemoveClipOpacityKey {
        clip,
        time: I64(time.ticks()),
    }
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
#[test]
fn actual_mcp_opacity_keys_read_sample_retry_noop_rollback_one_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.transform.opacity.set_at(Time::ZERO, -0.0, true);
        clip.transform.opacity.keyframes[0].easing = Easing::Linear;
        clip.transform
            .opacity
            .set_at(Time::from_millis(2000), 1.0, true);
        clip.transform.opacity.keyframes[1].easing = Easing::Hold;
        clip.transform.rotation.set_at(Time(17), 12.5, true);
        clip.audio.volume.set_at(Time(31), 0.25, true);
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained caption".into(),
        );
    });
    let clip = U64(f.clip.0);
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(125) + Time(7);
    f.app.state.timeline.range = Some((Time(1), Time::from_millis(1900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    let (pipe, token) = f.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    f.own_worker(thread::spawn(move || {
        let result = (|| -> io::Result<()> {
            let mut client = Client::connect(&pipe, &token)?;
            serve(
                Input {
                    lines: input,
                    current: Cursor::new(Vec::new()),
                },
                Output {
                    line: Vec::new(),
                    replies: output,
                },
                |request| client.exchange(request),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let Outcome::Inspection(initial) = exchange(&mut f, &send, &replies, inspect(1))
        .result
        .unwrap()
    else {
        panic!("bootstrap")
    };
    let raw = initial.clips[0].opacity_keys.as_ref().unwrap();
    assert_eq!(raw.key_count, U64(2));
    assert_eq!(raw.keys[0].value.as_ref().unwrap().as_str(), "-0");
    assert!(!raw.keys_truncated);
    let changes = vec![
        upsert(clip, Time::ZERO, 250000),
        upsert(clip, Time::from_millis(1000), 500000),
    ];
    let change_request = edit(2, &initial.document, changes.clone());
    let reply = exchange(&mut f, &send, &replies, change_request.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one key batch")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::UpsertClipOpacityKey { clip },
            EditResult::UpsertClipOpacityKey { clip }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let channel = &mut expected.timeline.tracks[0].clips[0].transform.opacity;
    channel.set_at(Time::ZERO, 0.25, true);
    channel.set_at(Time::from_millis(1000), 0.5, true);
    assert_eq!(f.app.root_project(), &expected);
    let channel = &f.app.root_project().timeline.tracks[0].clips[0]
        .transform
        .opacity;
    assert_eq!(channel.keyframes[0].easing, Easing::Linear);
    assert_eq!(channel.keyframes[1].easing, Easing::EaseInOut);
    assert_eq!(channel.keyframes[2].easing, Easing::Hold);
    // Literal linear quarter-to-half midpoint and default-eased half-to-one midpoint.
    assert_eq!(channel.at(Time::from_millis(500)), 0.375);
    assert_eq!(channel.at(Time::from_millis(1500)), 0.75);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change_request), reply);
    assert!(matches!(
        exchange(&mut f, &send, &replies, edit(3, &document, changes.clone())).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(4, &document, vec![remove(clip, Time::from_millis(500))])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    let failure = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            5,
            &document,
            vec![
                remove(clip, Time::from_millis(1000)),
                upsert(U64(u64::MAX), Time::ZERO, 0),
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(6, &initial.document, vec![remove(clip, Time::ZERO)])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(7))
        .result
        .unwrap()
    else {
        panic!("read keys")
    };
    let raw = read.clips[0].opacity_keys.as_ref().unwrap();
    assert_eq!(raw.key_count, U64(3));
    assert_eq!(raw.keys[1].time, I64(Time::from_millis(1000).ticks()));
    assert_eq!(raw.keys[1].value.as_ref().unwrap().as_str(), "0.5");
    let path = f.path("opacity-keys.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(8);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .opacity
            .keyframes[0]
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    let mut redo = request(9);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    // Explicit raw legacy observation, not an ordinary user edit. Pure no-ops
    // must not create a NaN-induced history entry or revoke asynchronous custody.
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN
    });
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(10))
        .result
        .unwrap()
    else {
        panic!("fresh legacy observation")
    };
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    assert!(matches!(
        exchange(&mut f, &send, &replies, edit(11, &read.document, changes)).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(
                12,
                &read.document,
                vec![remove(clip, Time::from_millis(500))]
            )
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}

#[test]
fn actual_mcp_background_palette_motion_opacity_batch_roundtrips_one_undo() {
    use crate::automation::protocol::{
        BackgroundCreateKind, ClipBackgroundMotion, ClipBackgroundPalette,
    };
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let original = f.app.root_project().clone();
    let row = U64(original.timeline.tracks[0].id.0);
    let start = original.timeline.end() + Time::from_millis(1000);
    let duration = Time::from_millis(2000);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let (pipe, token) = f.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    f.own_worker(thread::spawn(move || {
        let result = (|| -> io::Result<()> {
            let mut client = Client::connect(&pipe, &token)?;
            serve(
                Input {
                    lines: input,
                    current: Cursor::new(Vec::new()),
                },
                Output {
                    line: Vec::new(),
                    replies: output,
                },
                |r| client.exchange(r),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let Outcome::Inspection(initial) = exchange(&mut f, &send, &replies, inspect(1))
        .result
        .unwrap()
    else {
        panic!("initial document")
    };
    let created = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            2,
            &initial.document,
            vec![Edit::AddBackground {
                track: row,
                start: I64(start.ticks()),
                duration: I64(duration.ticks()),
                kind: BackgroundCreateKind::Flow,
            }],
        ),
    );
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = created.result.unwrap()
    else {
        panic!("create background")
    };
    let [EditResult::AddBackground { clip }] = operations.as_slice() else {
        panic!("new clip ID")
    };
    let clip = *clip;
    let created_project = f.app.root_project().clone();
    let colors = [[7, 19, 31, 255], [43, 59, 71, 127], [83, 97, 109, 0]];
    let style = edit(
        3,
        &document,
        vec![
            Edit::SetBackgroundColors { clip, colors },
            Edit::SetBackgroundMotion {
                clip,
                speed_ppm: U64(500000),
                scale_ppm: U64(2000000),
                angle_millidegrees: U64(90000),
            },
            upsert(clip, Time::ZERO, 250000),
            upsert(clip, duration, 750000),
        ],
    );
    let styled_reply = exchange(&mut f, &send, &replies, style.clone());
    assert!(
        matches!(&styled_reply.result, Ok(Outcome::Edited { changed: true, operations, .. }) if operations.len() == 4)
    );
    let styled = f.app.root_project().clone();
    let saved = styled.timeline.clip(ct_model::ClipId(clip.0)).unwrap();
    let ct_model::ClipSource::Background(bg) = &saved.source else {
        panic!("background source")
    };
    assert_eq!(bg.kind, ct_model::BackgroundKind::Flow);
    assert_eq!(bg.colors, colors);
    assert_eq!((bg.speed, bg.scale, bg.angle), (0.5, 2.0, 90.0));
    assert_eq!(
        (saved.start, saved.duration, saved.source_in),
        (start, duration, Time::ZERO)
    );
    assert_eq!(saved.transform.opacity.at(Time::from_millis(1000)), 0.5);
    let mut retained = styled.timeline.tracks.clone();
    for track in &mut retained {
        track.clips.retain(|c| c.id.0 != clip.0);
    }
    assert_eq!(retained, original.timeline.tracks);
    assert_eq!(styled.timeline.captions, original.timeline.captions);
    assert_eq!(styled.timeline.markers, original.timeline.markers);
    assert_eq!(styled.timeline.camera, original.timeline.camera);
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(4))
        .result
        .unwrap()
    else {
        panic!("read combined authoring")
    };
    let raw = read.clips.iter().find(|c| c.id == clip).unwrap();
    assert_eq!(
        raw.background_palette,
        Some(ClipBackgroundPalette::Saved {
            kind: ct_model::BackgroundKind::Flow,
            colors
        })
    );
    let Some(ClipBackgroundMotion::Saved {
        speed,
        scale,
        angle,
    }) = &raw.background_motion
    else {
        panic!("motion summary")
    };
    assert_eq!(
        (
            speed.as_ref().unwrap().as_str(),
            scale.as_ref().unwrap().as_str(),
            angle.as_ref().unwrap().as_str()
        ),
        ("0.5", "2", "90")
    );
    assert_eq!(raw.opacity_keys.as_ref().unwrap().key_count, U64(2));
    let path = f.path("combined-background-authoring.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &styled
    );
    let mut undo = request(5);
    undo.document = Some(read.document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one styling Undo")
    };
    assert_eq!(f.app.root_project(), &created_project);
    let before_retry = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, style), styled_reply);
    assert_eq!(history(&f), before_retry);
    assert_eq!(f.app.root_project(), &created_project);
    let mut redo = request(6);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &styled);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
