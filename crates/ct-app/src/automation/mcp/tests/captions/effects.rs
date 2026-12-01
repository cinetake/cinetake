//! Readback closes the existing typed effect-edit loop over the real local pipe.
use super::*;
use crate::automation::protocol::{CaptionFadeInfo, CaptionTypewriterInfo, DocumentRef};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    let sequence = request.sequence;
    send.send(lines(&[call(100, &request)])).unwrap();
    let reply = typed(&answer(fixture, replies));
    assert_eq!(reply.sequence, sequence);
    reply
}
fn command(sequence: u64, document: DocumentRef, value: Command) -> Request {
    let mut req = request(sequence);
    req.document = Some(document);
    req.command = value;
    req
}
fn readback(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: u64,
    document: DocumentRef,
) -> CaptionInspection {
    let project = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    let reply = exchange(
        fixture,
        send,
        replies,
        command(
            sequence,
            document,
            Command::InspectCaptions {
                offset: U64(0),
                limit: 64,
            },
        ),
    );
    assert_eq!(fixture.app.root_project(), &project);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    let Outcome::CaptionInspection(page) = reply.result.unwrap() else {
        panic!("bounded accepted caption page expected");
    };
    page
}

#[test]
fn actual_mcp_effect_readback_tracks_canonical_zero_clear_undo_and_reopen_without_read_edits() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let imported = "WEBVTT\r\n\r\nalpha\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nLiteral <caption>界\r\n\r\nbeta\r\n00:00:01.000 --> 00:00:01.800 align:end\r\nOther caption\r\n";
    let source = fixture.path("effect-readback-import.vtt");
    std::fs::write(&source, imported.as_bytes()).unwrap();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.captions = ct_model::captions::CaptionTrack::parse(
            imported,
            ct_model::captions::CaptionFormat::WebVtt,
        )
        .unwrap();
        project.timeline.captions.cues[0].style.text.bold = true;
    });
    let original = fixture.app.root_project().clone();
    let id = original.timeline.captions.cues[0].id;
    fixture.app.state.timeline.captions.selected = Some(id);
    let selection = fixture.app.state.selection.clone();
    let playhead = fixture.app.state.playhead;
    let range = fixture.app.state.timeline.range;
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
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let Outcome::Inspection(info) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("current reference expected");
    };
    let initial = readback(&mut fixture, &send, &replies, 2, info.document);
    assert_eq!(initial.captions[0].id.0, id.0);
    assert_eq!(initial.captions[0].fade, Some(CaptionFadeInfo::None));
    assert_eq!(
        initial.captions[0].typewriter,
        Some(CaptionTypewriterInfo::None)
    );
    let entry = Time::from_millis(100) + Time(7);
    let exit = Time::from_millis(50) + Time(11);
    let duration = Time::from_millis(300) + Time(13);
    let span = Time::from_millis(800);
    let set = Command::EditBatch {
        operations: vec![
            protocol::Edit::SetCaptionFade {
                caption: U64(id.0),
                entry: protocol::I64(entry.ticks()),
                exit: protocol::I64(exit.ticks()),
            },
            protocol::Edit::SetCaptionTypewriter {
                caption: U64(id.0),
                duration: protocol::I64(duration.ticks()),
            },
        ],
    };
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(3, initial.document, set),
    )
    .result
    .unwrap()
    else {
        panic!("existing effect setters expected");
    };
    let canonical = readback(&mut fixture, &send, &replies, 4, document);
    assert_eq!(
        canonical.captions[0].fade,
        Some(CaptionFadeInfo::Canonical {
            entry: protocol::I64(entry.ticks()),
            exit: protocol::I64(exit.ticks())
        })
    );
    assert_eq!(
        canonical.captions[0].typewriter,
        Some(CaptionTypewriterInfo::Canonical {
            duration: protocol::I64(duration.ticks())
        })
    );
    assert!(canonical.captions[0].has_fade && canonical.captions[0].has_typewriter);
    let mut expected = original.clone();
    let cue = expected.timeline.captions.cue_mut(id).unwrap();
    cue.fade = Some(CaptionFade::with_durations(span, entry, exit).unwrap());
    cue.typewriter = Some(CaptionTypewriter::with_reveal_duration(span, duration).unwrap());
    assert_eq!(fixture.app.root_project(), &expected);
    let saved = fixture.path("caption-effects-readback.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let zero = Command::EditBatch {
        operations: vec![
            protocol::Edit::SetCaptionFade {
                caption: U64(id.0),
                entry: protocol::I64(0),
                exit: protocol::I64(0),
            },
            protocol::Edit::SetCaptionTypewriter {
                caption: U64(id.0),
                duration: protocol::I64(0),
            },
        ],
    };
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(5, canonical.document, zero),
    )
    .result
    .unwrap()
    else {
        panic!("existing zero setters expected");
    };
    let zeros = readback(&mut fixture, &send, &replies, 6, document);
    assert_eq!(
        zeros.captions[0].fade,
        Some(CaptionFadeInfo::Canonical {
            entry: protocol::I64(0),
            exit: protocol::I64(0)
        })
    );
    assert_eq!(
        zeros.captions[0].typewriter,
        Some(CaptionTypewriterInfo::Canonical {
            duration: protocol::I64(0)
        })
    );
    assert!(zeros.captions[0].has_fade && zeros.captions[0].has_typewriter);
    let zero_project = fixture.app.root_project().clone();
    let clear = Command::EditBatch {
        operations: vec![
            protocol::Edit::ClearCaptionFade { caption: U64(id.0) },
            protocol::Edit::ClearCaptionTypewriter { caption: U64(id.0) },
        ],
    };
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(7, zeros.document, clear),
    )
    .result
    .unwrap()
    else {
        panic!("existing effect clears expected");
    };
    let none = readback(&mut fixture, &send, &replies, 8, document);
    assert_eq!(
        (none.captions[0].fade, none.captions[0].typewriter),
        (
            Some(CaptionFadeInfo::None),
            Some(CaptionTypewriterInfo::None)
        )
    );
    assert!(!none.captions[0].has_fade && !none.captions[0].has_typewriter);
    assert_eq!(fixture.app.root_project(), &original);
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(9, none.document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one clear Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &zero_project);
    let restored_zero = readback(&mut fixture, &send, &replies, 10, document);
    assert_eq!(
        restored_zero.captions[0].fade,
        Some(CaptionFadeInfo::Canonical {
            entry: protocol::I64(0),
            exit: protocol::I64(0)
        })
    );
    assert_eq!(
        restored_zero.captions[0].typewriter,
        Some(CaptionTypewriterInfo::Canonical {
            duration: protocol::I64(0)
        })
    );
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(11, restored_zero.document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one zero-set Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &expected);
    let restored = readback(&mut fixture, &send, &replies, 12, document);
    assert_eq!(restored.captions[0].fade, canonical.captions[0].fade);
    assert_eq!(
        restored.captions[0].typewriter,
        canonical.captions[0].typewriter
    );
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(13, restored.document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one original-set Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let final_page = readback(&mut fixture, &send, &replies, 14, document);
    assert_eq!(
        (
            final_page.captions[0].fade,
            final_page.captions[0].typewriter
        ),
        (
            Some(CaptionFadeInfo::None),
            Some(CaptionTypewriterInfo::None)
        )
    );
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &original
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    assert_eq!(fixture.app.state.timeline.captions.selected, Some(id));
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        (playhead, range)
    );
    assert_eq!(std::fs::read(&source).unwrap(), imported.as_bytes());
    fixture.close();
}

#[path = "effects/colors.rs"]
mod colors;

#[path = "effects/alignment.rs"]
mod alignment;

#[path = "effects/unit_commands.rs"]
mod unit_commands;

#[path = "effects/track_names.rs"]
mod track_names;

#[path = "effects/clip_speed.rs"]
mod clip_speed;
#[path = "effects/track_gain.rs"]
mod track_gain;

#[path = "effects/clip_trim.rs"]
mod clip_trim;

#[path = "effects/duplicate_clips.rs"]
mod duplicate_clips;

#[path = "effects/move_track.rs"]
mod move_track;

#[path = "effects/clip_limiter.rs"]
mod clip_limiter;

#[path = "effects/clip_compressor.rs"]
mod clip_compressor;

#[path = "effects/clip_noise_removal.rs"]
mod clip_noise_removal;

#[path = "effects/clip_levels.rs"]
mod clip_levels;

#[path = "effects/group_edits.rs"]
mod group_edits;

#[path = "effects/clip_transitions.rs"]
mod clip_transitions;
