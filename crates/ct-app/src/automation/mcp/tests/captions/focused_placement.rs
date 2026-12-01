//! One real approved import -> existing8s Group -> local placement -> Root PCM.
use super::*;
use crate::automation::protocol::{
    ClipGroupInfo, ClipMediaBinding, ClipStreamIndex, DocumentRef, I64, Inspection, MediaNullable,
    PlacementAudio, TimelineEndInfo,
};
use ct_engine::mixer::OfflineMixer;
use ct_model::{Clip, ClipId, ClipSource, Group, Timeline};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
}
fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn fresh(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let req = next(
        sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(f, send, replies, &req).result.unwrap() else {
        panic!("fresh reference expected")
    };
    page
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn refuse(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) {
    let project = f.app.root_project().clone();
    let h = history(f);
    let view = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    assert_eq!(
        exchange(f, send, replies, req).result.unwrap_err().code,
        Code::InvalidEdit
    );
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(history(f), h);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        view
    );
}
fn focused(media: U64, track: U64, at: Time) -> Command {
    Command::PlaceMediaInFocus {
        media,
        track,
        at: I64(at.ticks()),
        audio: PlacementAudio::Global { index: U64(2) },
    }
}

#[test]
fn actual_mcp_focused_approved_placement_preserves_eight_second_wrapper_pcm_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for audio in [
        json!({"mode":"first"}),
        json!({"mode":"global","index":"18446744073709551615"}),
    ] {
        let wire = json!({"command":"place_media_in_focus","media":"1","track":"2","at":"0","audio":audio});
        assert_eq!(
            serde_json::to_value(serde_json::from_value::<Command>(wire.clone()).unwrap()).unwrap(),
            wire
        );
    }
    for audio in [
        json!(null),
        json!("first"),
        json!({"mode":"first","index":"2"}),
        json!({"mode":"global"}),
        json!({"mode":"global","index":2}),
        json!({"mode":"global","index":"02"}),
        json!({"mode":"none"}),
    ] {
        assert!(serde_json::from_value::<Command>(json!({"command":"place_media_in_focus","media":"1","track":"2","at":"0","audio":audio})).is_err());
    }
    assert!(
        serde_json::from_value::<Command>(
            json!({"command":"place_media_in_focus","media":"1","track":"2","at":"0"})
        )
        .is_err()
    );
    let mut invalid = request(1);
    invalid.command = focused(U64(1), U64(1), Time(-1));
    assert_eq!(invalid.validate().unwrap_err().code, Code::InvalidEdit);
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let mut group = None;
    let mut child_color = None;
    // Pre-existing group: ordinary source/window8s, parent start2s, normal speed.
    // Its old8s child color fixes the scope end; the second child track is free.
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.sample_rate = 16000;
        project.timeline.add_track(1);
        let mut child = Timeline::with_tracks(2);
        child_color = Some(
            child
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(8000),
                        ClipSource::Color([30, 50, 70, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
        child.captions.add(
            Time::from_millis(100),
            Time::from_millis(900),
            "Retained child cue".into(),
        );
        let mut wrapper = Clip::new(
            Time::from_millis(2000),
            Time::from_millis(8000),
            ClipSource::Group(Box::new(Group::new(child))),
            Time::ZERO,
            Some(Time::from_millis(8000)),
        );
        wrapper.name = Some("Existing eight-second group".into());
        group = Some(project.timeline.insert_clip(1, wrapper).unwrap());
    });
    let group = group.unwrap();
    let child_color = child_color.unwrap();
    f.app.set_selection(vec![root_clip]);
    let seed = crate::p4_joint_stream::Fixture::new();
    let source = f.path("approved-focused-joint.mkv");
    std::fs::copy(seed.source(), &source).unwrap();
    drop(seed);
    let info = ct_media::probe(&source).unwrap();
    assert_eq!(info.video[0].index, 0);
    assert_eq!(
        info.audio
            .iter()
            .map(|audio| (audio.index, audio.channels))
            .collect::<Vec<_>>(),
        vec![(1, 1), (2, 1)]
    );
    assert!(Time::from_millis(2000) + info.duration <= Time::from_millis(8000));
    let source_bytes = std::fs::read(&source).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let root_track = U64(f.app.project().timeline.tracks[0].id.0);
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
                |req| client.exchange(req),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut f, &replies);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"];
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["command"]["const"] == "place_media_in_focus")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["command", "media", "track", "at", "audio"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    assert_eq!(
        rule["then"]["properties"]["audio"]["oneOf"][0]["additionalProperties"],
        false
    );
    let mut sequence = 1;
    let root = fresh(&mut f, &send, &replies, &mut sequence);
    let row = root
        .clips
        .iter()
        .find(|row| row.id == U64(group.0))
        .unwrap();
    assert_eq!(
        row.group,
        Some(ClipGroupInfo::Group {
            track_count: U64(2),
            clip_count: U64(1),
            canvas_override: MediaNullable::None,
            timeline_end: TimelineEndInfo::Known {
                time: I64(Time::from_millis(8000).ticks())
            }
        })
    );
    crate::automation::choose_media(&mut f.app, vec![source.clone()]);
    crate::automation::approve_input(&mut f.app);
    let req = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        media: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("explicit import approval expected")
    };
    let req = next(
        &mut sequence,
        Some(&root.document),
        Command::MediaImport { grant },
    );
    let started = exchange(&mut f, &send, &replies, &req);
    let Outcome::Import { job, .. } = started.result.as_ref().unwrap() else {
        panic!("owned import expected")
    };
    let job = *job;
    assert_eq!(exchange(&mut f, &send, &replies, &req), started);
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(began.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
    }
    let root = fresh(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&root.document),
        Command::JobStatus { job },
    );
    let Outcome::Import { state, items, .. } =
        exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("completed import expected")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 1);
    assert!(items[0].error.is_none());
    let media = items[0].media.unwrap();
    let imported = f.app.root_project().clone();
    assert_eq!(imported.media[0].info, info);
    let req = next(
        &mut sequence,
        Some(&root.document),
        focused(media, root_track, Time::from_millis(2000)),
    );
    refuse(&mut f, &send, &replies, &req); // New command is NON-root only.
    let req = next(
        &mut sequence,
        Some(&root.document),
        Command::FocusGroup { clip: U64(group.0) },
    );
    let Outcome::GroupFocused { document, .. } =
        exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("actual Group entry expected")
    };
    assert_eq!(document.focus, vec![U64(group.0)]);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::InspectTracks {
            offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::TracksInfo { inspection: tracks } =
        exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("focused saved tracks expected")
    };
    let track = tracks
        .tracks
        .iter()
        .find(|track| track.clip_count == U64(0))
        .unwrap();
    let track = track.id;
    f.app.set_selection(vec![child_color]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let view = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    // Old Root-only commands still refuse current Group focus, without mutation.
    for command in [
        Command::PlaceMedia {
            media,
            track,
            at: I64(Time::from_millis(2000).ticks()),
        },
        Command::PlaceMediaWithAudio {
            media,
            track,
            at: I64(Time::from_millis(2000).ticks()),
            audio_stream: U64(2),
        },
    ] {
        let req = next(&mut sequence, Some(&document), command);
        refuse(&mut f, &send, &replies, &req);
    }
    let req = next(
        &mut sequence,
        Some(&document),
        focused(media, track, Time::from_millis(7000)),
    );
    refuse(&mut f, &send, &replies, &req); // Never extend/normalize the8s wrapper.
    let before = history(&f);
    let local_at = Time::from_millis(2000);
    let placement = next(
        &mut sequence,
        Some(&document),
        focused(media, track, local_at),
    );
    let placed = exchange(&mut f, &send, &replies, &placement);
    let Outcome::MediaPlaced {
        document,
        media: got_media,
        track: got_track,
        clip,
        start,
        duration,
    } = placed.result.as_ref().unwrap()
    else {
        panic!("focused placement expected")
    };
    assert_eq!(
        (*got_media, *got_track, *start, *duration),
        (
            media,
            track,
            I64(local_at.ticks()),
            I64(info.duration.ticks())
        )
    );
    let document = document.clone();
    assert_eq!(document.focus, vec![U64(group.0)]);
    let clip = ClipId(clip.0);
    let mut incoming = crate::EditorApp::clip_for_media(&imported.media[0], local_at);
    let ClipSource::Media { audio_stream, .. } = &mut incoming.source else {
        panic!()
    };
    *audio_stream = Some(2);
    let mut expected = imported.clone();
    let expected_id = expected
        .timeline
        .at_path_mut(&[group])
        .unwrap()
        .insert_clip(1, incoming)
        .unwrap();
    assert_eq!(clip, expected_id);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "every old Root/wrapper field remains unchanged apart from the child insertion"
    );
    let wrapper = f.app.root_project().timeline.clip(group).unwrap();
    assert_eq!(
        (
            wrapper.start,
            wrapper.duration,
            wrapper.source_in,
            wrapper.source_len
        ),
        (
            Time::from_millis(2000),
            Time::from_millis(8000),
            Time::ZERO,
            Some(Time::from_millis(8000))
        )
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        view
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &placement), placed);
    assert_eq!(history(&f), h);
    let child = fresh(&mut f, &send, &replies, &mut sequence);
    assert_eq!(child.document, document);
    let row = child
        .clips
        .iter()
        .find(|row| row.id == U64(clip.0))
        .unwrap();
    assert_eq!(row.start, I64(local_at.ticks()));
    assert_eq!(row.duration, I64(info.duration.ticks()));
    assert_eq!(
        row.media_binding,
        Some(ClipMediaBinding::Media {
            media,
            video_stream: ClipStreamIndex::Index(U64(0)),
            audio_stream: ClipStreamIndex::Index(U64(2))
        })
    );
    // Root parent2s + local clip2s maps selected B source0 to Root4s. Normal
    // post-master16k stereo PCM, not a speech adapter or source-only decoder.
    let mut mixer = OfflineMixer::new(Arc::new(f.app.root_project().clone()), 16000);
    let mut pcm = vec![0.0_f32; 128_000 * 2];
    for (block, samples) in pcm.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, 16000), samples);
    }
    for frame in 0..128_000 {
        let expected = match frame {
            80_000..84_000 => 0.125,
            96_000..100_000 => -0.25,
            _ => 0.0,
        };
        assert_eq!(pcm[frame * 2], expected, "Root B frame{frame} L");
        assert_eq!(pcm[frame * 2 + 1], expected, "Root B frame{frame} R");
    }
    assert_eq!(Time::from_samples(128_000, 16000), Time::from_millis(8000));
    drop(mixer);
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("one child-placement Undo expected")
    };
    assert_eq!(f.app.root_project(), &imported);
    assert_eq!(f.app.doc.editor.undo_id(), before.1);
    assert_eq!(f.app.doc.editor.path(), &[group]);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("focused-global-audio-placement.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
