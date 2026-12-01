//! One generated native import -> stream pages -> explicit GLOBAL placement -> PCM.
use super::*;
use crate::automation::protocol::{
    ClipMediaBinding, ClipStreamIndex, DocumentRef, I64, Inspection, MediaStreamInfo,
};
use ct_engine::mixer::OfflineMixer;
use ct_model::{ClipId, ClipSource};
use std::{
    path::PathBuf,
    process::Command as ProcessCommand,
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
        panic!("fresh document expected")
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

fn source(f: &Fixture) -> (PathBuf, ct_model::MediaInfo) {
    // Existing four-second generated joint fixture has explicit video0/audio1/2,
    // source-specific starts, and independent signed PCM pulses. Only stream1 is
    // expanded; stream2/video are copied, never acquired or synthesized anew.
    let seed = crate::p4_joint_stream::Fixture::new();
    let source = f.path("approved-surround-and-mono.mkv");
    assert!(!source.exists());
    let mut command = ProcessCommand::new(crate::ffmpeg_tools::tool("ffmpeg"));
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-n",
            "-copyts",
            "-i",
        ])
        .arg(seed.source())
        .args([
            "-filter_complex",
            "[0:a:0]pan=5.1|c0=c0|c1=c0|c2=c0|c3=c0|c4=c0|c5=c0[a6]",
            "-map",
            "0:v:0",
            "-map",
            "[a6]",
            "-map",
            "0:a:1",
            "-c:v",
            "copy",
            "-c:a:0",
            "pcm_s16le",
            "-c:a:1",
            "copy",
            "-metadata:s:a:0",
            "title=Unsupported six channels",
            "-metadata:s:a:1",
            "title=Chosen mono B",
            "-avoid_negative_ts",
            "disabled",
        ])
        .arg(&source);
    std::fs::write(
        f.path("audio-choice-generation.command.txt"),
        format!("{command:?}\n"),
    )
    .unwrap();
    let output = command
        .output()
        .expect("existing selected FFmpeg tool for generated fixture");
    std::fs::write(f.path("audio-choice-generation.stdout.log"), &output.stdout).unwrap();
    std::fs::write(f.path("audio-choice-generation.stderr.log"), &output.stderr).unwrap();
    assert!(
        output.status.success(),
        "generated six-channel/mono fixture: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let info = ct_media::probe(&source).unwrap();
    assert!(!info.is_still_image);
    assert_eq!(info.video.len(), 1);
    assert_eq!(info.video[0].index, 0);
    assert_eq!(
        info.audio
            .iter()
            .map(|audio| (audio.index, audio.sample_rate, audio.channels))
            .collect::<Vec<_>>(),
        vec![(1, 16000, 6), (2, 16000, 1)]
    );
    assert_eq!(info.audio[1].title.as_deref(), Some("Chosen mono B"));
    assert!(info.duration >= Time::from_millis(4000));
    (source, info)
}

#[test]
fn actual_mcp_approved_global_audio_placement_streams_pcm_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let wire = json!({"command":"place_media_with_audio","media":"18446744073709551615","track":"1","at":"0","audio_stream":"2"});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Command>(wire.clone()).unwrap()).unwrap(),
        wire
    );
    for value in [json!(null), json!(2), json!("02"), json!("-1")] {
        let mut bad = wire.clone();
        bad["audio_stream"] = value;
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    let mut missing = wire.clone();
    missing.as_object_mut().unwrap().remove("audio_stream");
    assert!(serde_json::from_value::<Command>(missing).is_err());
    let mut extra = wire;
    extra["path"] = json!("unavailable.mkv");
    assert!(serde_json::from_value::<Command>(extra).is_err());
    let mut f = Fixture::new();
    let selected = f.clip;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.sample_rate = 16000;
    });
    f.app.set_selection(vec![selected]);
    f.app.state.playhead = Time(101);
    f.app.state.timeline.range = Some((Time(7), Time(1001)));
    let (source, info) = source(&f);
    let source_bytes = std::fs::read(&source).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let initial = f.app.root_project().clone();
    let initial_history = history(&f);
    let track = U64(initial.timeline.tracks[0].id.0);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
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
    assert!(
        schema["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("place_media_with_audio"))
    );
    let conditions = schema["allOf"].as_array().unwrap();
    let rule = conditions
        .iter()
        .find(|rule| rule["if"]["properties"]["command"]["const"] == "place_media_with_audio")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["command", "media", "track", "at", "audio_stream"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    let old = conditions
        .iter()
        .find(|rule| rule["if"]["properties"]["command"]["const"] == "place_media")
        .unwrap();
    assert_eq!(
        old["then"]["required"],
        json!(["command", "media", "track", "at"])
    );
    let mut sequence = 1;
    let root = fresh(&mut f, &send, &replies, &mut sequence);
    crate::automation::choose_media(&mut f.app, vec![source.clone()]);
    assert!(f.app.automation.view().pending_input.is_some());
    crate::automation::approve_input(&mut f.app);
    let req = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        media: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("actual explicit grant expected")
    };
    assert_eq!(f.app.root_project(), &initial);
    assert_eq!(history(&f), initial_history);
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
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "generated import must retire"
        );
        thread::sleep(Duration::from_millis(2));
    }
    let current = fresh(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&current.document),
        Command::JobStatus { job },
    );
    let Outcome::Import { state, items, .. } =
        exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("retained import result expected")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 1);
    assert!(items[0].error.is_none());
    let media = items[0].media.unwrap();
    let imported = f.app.root_project().clone();
    let imported_history = history(&f);
    assert_eq!(imported.media[0].info, info);
    let req = next(
        &mut sequence,
        Some(&current.document),
        Command::InspectMediaStreams {
            media,
            offset: U64(0),
            limit: 2,
        },
    );
    let Outcome::MediaStreamsInfo { inspection: page } =
        exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("bounded source stream page expected")
    };
    assert_eq!(
        (
            page.media,
            page.stream_count,
            page.streams.len(),
            page.next_offset
        ),
        (media, U64(3), 2, Some(U64(2)))
    );
    assert!(matches!(
        &page.streams[0],
        MediaStreamInfo::Video {
            index: U64(0),
            width: U64(16),
            height: U64(16),
            ..
        }
    ));
    assert!(matches!(
        &page.streams[1],
        MediaStreamInfo::Audio {
            index: U64(1),
            sample_rate: U64(16000),
            channels: U64(6),
            ..
        }
    ));
    let req = next(
        &mut sequence,
        Some(&page.document),
        Command::InspectMediaStreams {
            media,
            offset: U64(2),
            limit: 2,
        },
    );
    let Outcome::MediaStreamsInfo { inspection: page } =
        exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("remaining raw GLOBAL stream expected")
    };
    assert_eq!(
        (page.stream_count, page.streams.len(), page.next_offset),
        (U64(3), 1, None)
    );
    let MediaStreamInfo::Audio {
        index: U64(2),
        sample_rate: U64(16000),
        channels: U64(1),
        title,
        title_truncated: false,
    } = &page.streams[0]
    else {
        panic!("explicit mono alternative expected")
    };
    assert_eq!(title.as_ref().map(String::as_str), Some("Chosen mono B"));
    let document = page.document;
    assert_eq!(f.app.root_project(), &imported);
    assert_eq!(history(&f), imported_history);
    let at = Time::from_millis(2000);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::PlaceMedia {
            media,
            track,
            at: I64(at.ticks()),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit,
        "default still refuses the unsupported first audio; no fallback"
    );
    assert_eq!(f.app.root_project(), &imported);
    assert_eq!(history(&f), imported_history);
    let choice = next(
        &mut sequence,
        Some(&document),
        Command::PlaceMediaWithAudio {
            media,
            track,
            at: I64(at.ticks()),
            audio_stream: U64(2),
        },
    );
    let placed = exchange(&mut f, &send, &replies, &choice);
    let Outcome::MediaPlaced {
        document,
        clip,
        media: got_media,
        track: got_track,
        start,
        duration,
    } = placed.result.as_ref().unwrap()
    else {
        panic!("explicit GLOBAL2 placement expected")
    };
    assert_eq!(
        (*got_media, *got_track, *start, *duration),
        (media, track, I64(at.ticks()), I64(info.duration.ticks()))
    );
    let document = document.clone();
    let clip = ClipId(clip.0);
    let mut incoming = crate::EditorApp::clip_for_media(&imported.media[0], at);
    let ClipSource::Media { audio_stream, .. } = &mut incoming.source else {
        panic!()
    };
    *audio_stream = Some(2);
    let mut expected = imported.clone();
    let expected_id = expected.timeline.insert_clip(0, incoming).unwrap();
    assert_eq!(clip, expected_id);
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let changed_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &choice), placed);
    assert_eq!(history(&f), changed_history);
    let page = fresh(&mut f, &send, &replies, &mut sequence);
    assert_eq!(page.document, document);
    let row = page.clips.iter().find(|row| row.id == U64(clip.0)).unwrap();
    assert_eq!(
        row.media_binding,
        Some(ClipMediaBinding::Media {
            media,
            video_stream: ClipStreamIndex::Index(U64(0)),
            audio_stream: ClipStreamIndex::Index(U64(2))
        })
    );
    let saved_clip = expected.timeline.clip(clip).unwrap();
    assert_eq!(saved_clip.source_in, Time::ZERO);
    assert_eq!(saved_clip.source_len, Some(info.duration));
    assert_eq!(saved_clip.speed.ppm(), 1_000_000);
    // Ordinary post-master 16k stereo mixer, not a speech adapter or source-only
    // decoder. SourceB pulse references are literal, independent from new code.
    let mut mixer = OfflineMixer::new(Arc::new(expected.clone()), 16000);
    let mut pcm = vec![0.0_f32; 96_000 * 2];
    for (block, samples) in pcm.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, 16000), samples);
    }
    for frame in 0..96_000 {
        let expected = match frame {
            48_000..52_000 => 0.125,
            64_000..68_000 => -0.25,
            _ => 0.0,
        };
        assert_eq!(pcm[frame * 2], expected, "GLOBAL2 frame{frame} L");
        assert_eq!(pcm[frame * 2 + 1], expected, "GLOBAL2 frame{frame} R");
    }
    assert_eq!(Time::from_samples(96_000, 16000), Time::from_millis(6000));
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("one placement Undo expected")
    };
    assert_eq!(f.app.root_project(), &imported);
    assert_eq!(f.app.doc.editor.undo_id(), imported_history.1);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("explicit-global-audio-placement.ctproj");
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
    drop(mixer);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
