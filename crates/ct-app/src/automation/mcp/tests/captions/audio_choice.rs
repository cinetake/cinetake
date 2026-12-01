//! Authenticated service/MCP editing with declared stream metadata, no source decode.
use super::*;
use crate::automation::protocol::{ClipMediaBinding, ClipStreamIndex, Inspection};
use ct_model::{ClipSource, MediaId, MediaItem};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    send.send(lines(&[call(100, request)])).unwrap();
    typed(&answer(fixture, replies))
}

fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(info) = reply.result.as_ref().unwrap() else {
        panic!("bounded clip inspection expected")
    };
    info
}

#[test]
fn actual_mcp_audio_choice_inspect_global_binding_retry_noop_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let source = fixture.path("declared-audio-choice.bin");
    let bytes = b"Generated controller admission fixture; declared stream metadata is not a decoded media claim.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let media = MediaId(9_007_199_254_740_993);
    fixture.app.doc.editor.apply_untracked(|project| {
        project.media.push(MediaItem {
            id: media, path: source.clone(), name: "Generated declared stream choices".into(), cursor: None,
            info: ct_model::MediaInfo {
                duration: Time::from_millis(2000), container: "declared controller fixture".into(),
                video: Vec::new(),
                audio: [2, 7].into_iter().map(|index| ct_model::media::AudioStreamInfo {
                    index, sample_rate: 16_000, channels: 1, codec: "declared-only".into(), bit_rate: None, title: Some("Same title".into()),
                }).collect(), file_size: bytes.len() as u64, is_still_image: false,
            },
            provenance: None,
        });
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Media { media, video_stream: None, audio_stream: Some(2) };
        clip.source_in = Time(17);
        clip.name = Some("Preserve this clip".into());
        clip.audio.keep_pitch = false;
        project.timeline.captions = ct_model::captions::CaptionTrack::parse(
            "WEBVTT\r\n\r\nmanual\r\n00:00:00.100 --> 00:00:01.800 align:start\r\nLiteral <manual>\r\n",
            ct_model::captions::CaptionFormat::WebVtt,
        ).unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
        cue.style.text.bold = true;
    });
    fixture.app.media.reset_for(fixture.app.doc.root_project());
    assert_eq!(
        fixture.app.media.get(media).unwrap().status,
        crate::media_library::EntryStatus::Ready
    );
    fixture.app.set_selection(vec![fixture.clip]);
    fixture.app.state.playhead = Time(101);
    fixture.app.state.timeline.range = Some((Time(7), Time::from_millis(1500)));
    let selection = fixture.app.state.selection.clone();
    let playhead = fixture.app.state.playhead;
    let range = fixture.app.state.timeline.range;
    let original = fixture.app.root_project().clone();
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
                |request| client.exchange(request),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut fixture, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let schema = answer(&mut fixture, &replies);
    let fields =
        &schema["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"];
    assert!(
        fields["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("choose_audio_stream"))
    );
    for field in ["clip", "audio_stream"] {
        assert_eq!(fields[field]["type"], "string");
    }
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let initial = exchange(&mut fixture, &send, &replies, &inspect);
    assert_eq!(page(&initial).selected_clips, vec![U64(fixture.clip.0)]);
    let binding = |index| {
        Some(ClipMediaBinding::Media {
            media: U64(media.0),
            video_stream: ClipStreamIndex::None,
            audio_stream: ClipStreamIndex::Index(U64(index)),
        })
    };
    assert_eq!(page(&initial).clips[0].media_binding, binding(2));
    let mut choose = request(2);
    choose.document = Some(page(&initial).document.clone());
    choose.command = Command::ChooseAudioStream {
        clip: U64(fixture.clip.0),
        audio_stream: U64(7),
    };
    let chosen = exchange(&mut fixture, &send, &replies, &choose);
    let Outcome::AudioStreamChosen {
        document,
        clip,
        audio_stream,
        changed: true,
    } = chosen.result.as_ref().unwrap()
    else {
        panic!("explicit choice expected")
    };
    assert_eq!((*clip, *audio_stream), (U64(fixture.clip.0), U64(7)));
    let mut expected = original.clone();
    let ClipSource::Media { audio_stream, .. } = &mut expected.timeline.tracks[0].clips[0].source
    else {
        unreachable!()
    };
    *audio_stream = Some(7);
    assert_eq!(fixture.app.root_project(), &expected);
    let changed_history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    let mut readback = inspect.clone();
    readback.sequence = U64(3);
    readback.document = Some(document.clone());
    let readback = exchange(&mut fixture, &send, &replies, &readback);
    assert_eq!(page(&readback).clips[0].media_binding, binding(7));
    assert_eq!(exchange(&mut fixture, &send, &replies, &choose), chosen);
    let mut noop = choose.clone();
    noop.sequence = U64(4);
    noop.document = Some(page(&readback).document.clone());
    let noop = exchange(&mut fixture, &send, &replies, &noop);
    let Outcome::AudioStreamChosen {
        document,
        changed: false,
        ..
    } = noop.result.unwrap()
    else {
        panic!("equal admitted value is a no-op")
    };
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        changed_history
    );
    let saved = fixture.path("chosen-global-audio.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut stale = choose.clone();
    stale.sequence = U64(5);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(fixture.app.root_project(), &expected);
    let mut undo = request(6);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let undo = exchange(&mut fixture, &send, &replies, &undo);
    let Outcome::History {
        document,
        changed: true,
        can_undo: false,
        ..
    } = undo.result.unwrap()
    else {
        panic!("one choice Undo expected")
    };
    assert_eq!(fixture.app.root_project(), &original);
    let mut read_restored = inspect.clone();
    read_restored.sequence = U64(7);
    read_restored.document = Some(document);
    assert_eq!(
        page(&exchange(&mut fixture, &send, &replies, &read_restored)).clips[0].media_binding,
        binding(2)
    );
    assert_eq!(exchange(&mut fixture, &send, &replies, &choose), chosen);
    assert_eq!(
        fixture.app.root_project(),
        &original,
        "a retry after Undo returns its old receipt without rebinding"
    );
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &original
    );
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(fixture.app.state.playhead, playhead);
    assert_eq!(fixture.app.state.timeline.range, range);
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
