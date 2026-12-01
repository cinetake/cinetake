//! Exact partner trims over the authenticated service and generated literal PCM.
use super::*;
use crate::automation::{
    edits::clip_speed_api_tests::install,
    protocol::{ClipTrimEdge, I64},
};

fn write_source(path: &std::path::Path) {
    let payload = 64_000_u32 * 4;
    let mut bytes = Vec::with_capacity(44 + payload as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + payload).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_000_u32.to_le_bytes());
    bytes.extend_from_slice(&64_000_u32.to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&payload.to_le_bytes());
    for frame in 0..64_000 {
        let value = ((frame / 4_000 + 1) * 512) as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

fn check_pcm(project: &ct_model::Project, output: &std::path::Path) {
    use ct_engine::{
        export::{ExportJob, ExportKind, export},
        mixer::OfflineMixer,
    };
    use ct_media::{AudioDecodePolicy, AudioDecoder, AudioSettings, Container, MuxOptions};
    use std::sync::{Arc, atomic::AtomicBool};
    let mut expected = vec![0.0; 32_000 * 2];
    for frame in 4_000..24_000 {
        let source_frame = 10_400 + frame - 4_000;
        let sample = ((source_frame / 4_000 + 1) * 512) as f32 / 32768.0 * 2.0;
        expected[frame * 2] = sample;
        expected[frame * 2 + 1] = sample;
    }
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), 16_000);
    let mut actual = vec![0.0; expected.len()];
    for (block, samples) in actual.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, 16_000), samples);
    }
    assert_eq!(
        actual, expected,
        "literal two-track source window .65..1.9s at timeline .25..1.5s"
    );
    let job = ExportJob {
        path: output.into(),
        range: (Time::ZERO, Time::from_millis(2000)),
        size: [32, 16],
        frame_rate: ct_model::FrameRate::FPS_30,
        kind: ExportKind::Audio(AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 16_000,
            channels: 2,
            bitrate: None,
        }),
        chapters: false,
        mux: MuxOptions {
            container: Container::Wav,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    export(project, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
    let mut decoder = AudioDecoder::open_with_policy(
        output,
        Some(0),
        16_000,
        2,
        AudioDecodePolicy::RequireContinuousTiming,
    )
    .unwrap();
    let mut decoded = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert_eq!(
            chunk.pts,
            Time::from_samples((decoded.len() / 2) as i64, 16_000)
        );
        decoded.extend(chunk.samples);
    }
    assert!(decoder.next_chunk().unwrap().is_none());
    assert_eq!(
        decoded, expected,
        "float WAV preserves the same retained source samples"
    );
}

fn trim(id: ct_model::ClipId, edge: ClipTrimEdge, time: Time) -> protocol::Edit {
    protocol::Edit::TrimClip {
        clip: U64(id.0),
        edge,
        time: I64(time.ticks()),
    }
}

#[test]
fn actual_mcp_exact_trim_preserves_partner_sources_retry_noop_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let source = fixture.path("generated-mcp-trim.wav");
    let (first, partner, _) = install(&mut fixture.app, &source);
    write_source(&source);
    let source_bytes = std::fs::read(&source).unwrap();
    let info = ct_media::probe(&source).unwrap();
    assert_eq!(info.audio[0].index, 0);
    fixture.app.doc.editor.apply_untracked(|project| {
        project.media[0].info = info;
        for id in [first, partner] {
            let at = project.timeline.find(id).unwrap();
            if let ct_model::ClipSource::Media { audio_stream, .. } =
                &mut project.timeline.tracks[at.track].clips[at.index].source
            {
                *audio_stream = Some(0);
            }
        }
    });
    let original = fixture.app.root_project().clone();
    let ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
    );
    let mut expected = original.clone();
    expected
        .timeline
        .trim_start(first, Time::from_millis(250))
        .unwrap();
    expected
        .timeline
        .trim_end(first, Time::from_millis(1500))
        .unwrap();
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    fixture.own_worker(thread::spawn(move || {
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
        answer(&mut fixture, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(initial) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("inspection expected")
    };
    let stale = initial.document.clone();
    let edits = command(
        2,
        initial.document,
        Command::EditBatch {
            operations: vec![
                trim(first, ClipTrimEdge::Start, Time::from_millis(250)),
                trim(first, ClipTrimEdge::End, Time::from_millis(1500)),
            ],
        },
    );
    let reply = exchange(&mut fixture, &send, &replies, edits.clone());
    let Outcome::Edited {
        changed: true,
        document,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("two trims in one transaction expected")
    };
    let document = document.clone();
    assert_eq!(
        operations,
        &vec![
            protocol::EditResult::TrimClip {
                clip: U64(first.0),
                time: I64(Time::from_millis(250).ticks())
            },
            protocol::EditResult::TrimClip {
                clip: U64(first.0),
                time: I64(Time::from_millis(1500).ticks())
            },
        ]
    );
    assert_eq!(fixture.app.root_project(), &expected);
    check_pcm(&expected, &fixture.path("trimmed-literal.wav"));
    for id in [first, partner] {
        let clip = fixture.app.root_project().timeline.clip(id).unwrap();
        assert_eq!(clip.start, Time::from_millis(250));
        assert_eq!(clip.duration, Time::from_millis(1250));
        assert_eq!(clip.source_in, Time::from_millis(650));
        assert_eq!(
            clip.transform.rotation.keyframes[0].time,
            Time::from_millis(750)
        );
    }
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    assert_eq!(exchange(&mut fixture, &send, &replies, edits), reply);
    let Outcome::Edited {
        changed: false,
        document,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            3,
            document,
            Command::EditBatch {
                operations: vec![trim(first, ClipTrimEdge::End, Time::from_millis(1500))],
            },
        ),
    )
    .result
    .unwrap()
    else {
        panic!("same edge is a noop")
    };
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    let failure = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            4,
            stale,
            Command::EditBatch {
                operations: vec![trim(first, ClipTrimEdge::End, Time::from_millis(1250))],
            },
        ),
    );
    assert_eq!(failure.result.unwrap_err().code, Code::StaleDocument);
    assert_eq!(fixture.app.root_project(), &expected);
    let failed = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            5,
            document.clone(),
            Command::EditBatch {
                operations: vec![
                    trim(first, ClipTrimEdge::End, Time::from_millis(1250)),
                    protocol::Edit::RenameClip {
                        clip: U64(u64::MAX),
                        name: Some("refused".into()),
                    },
                ],
            },
        ),
    );
    assert!(failed.result.is_err());
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "later invalid edit rolls back the earlier trim"
    );
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    let saved = fixture.path("trimmed.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(6, document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one full Undo expected")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let Outcome::History { changed: true, .. } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(7, document, Command::Redo {}),
    )
    .result
    .unwrap() else {
        panic!("Redo expected")
    };
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(std::fs::read(source).unwrap(), source_bytes);
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
