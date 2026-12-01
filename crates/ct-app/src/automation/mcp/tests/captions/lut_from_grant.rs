//! Existing UI approval functions and real authenticated Client/MCP, generated cubes only.
use super::*;
use crate::automation::input_grants::ordinary_spelling;
use crate::automation::{
    protocol::{DocumentRef, Edit, Inspection},
    runtime::LutInputState,
};
use ct_model::{Clip, ClipId, ClipSource, Group, Project, Timeline, effects::LutFilter};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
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
fn inspect(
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
        panic!("inspect")
    };
    page
}
fn grants(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Option<U64> {
    let req = next(sequence, None, Command::Grants {});
    let Outcome::Grants {
        lut,
        project: None,
        media: None,
        ..
    } = exchange(f, send, replies, &req).result.unwrap()
    else {
        panic!("distinct LUT grant purpose")
    };
    lut
}
fn approve(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    path: &Path,
) -> U64 {
    crate::automation::choose_lut(&mut f.app, path.to_owned());
    assert_eq!(
        f.app.automation.view().lut_input.as_ref().unwrap().state,
        LutInputState::Review
    );
    let hold = Arc::new(AtomicBool::new(false));
    f.app.automation.session.as_mut().unwrap().inputs.lut.hold = Some(Arc::clone(&hold));
    crate::automation::approve_lut(&mut f.app);
    assert_eq!(
        f.app.automation.view().lut_input.as_ref().unwrap().state,
        LutInputState::Preparing
    );
    assert!(f.app.automation.is_busy());
    assert_eq!(
        grants(f, send, replies, sequence),
        None,
        "Approve has not yet published successful validation"
    );
    hold.store(true, Ordering::Release);
    let start = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        f.app.automation.view().lut_input.as_ref().unwrap().state,
        LutInputState::Ready
    );
    grants(f, send, replies, sequence).unwrap()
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
    code: Code,
) {
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(f);
    assert_eq!(
        exchange(f, send, replies, req).result.unwrap_err().code,
        code
    );
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(f), h);
}
fn result(reply: &Reply, clip: ClipId, expected: bool) -> DocumentRef {
    let Outcome::ClipLutSet {
        document,
        clip: returned,
        changed,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("LUT publication")
    };
    assert_eq!(*returned, U64(clip.0));
    assert_eq!(*changed, expected);
    document.clone()
}
fn pixels(project: &Project, expected: [u8; 4]) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    for (x, y) in [(16, 12), (48, 36)] {
        let at = (y * 64 + x) * 4;
        assert!(
            frame[at..at + 4]
                .iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "literal cube mix: {:?}",
            &frame[at..at + 4]
        );
    }
}
#[test]
fn actual_mcp_ui_approved_cube_default_preserved_strength_pixels_one_shot_noop_rollback_undo_save_nested()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let a = f.path("generated-a.cube");
    let b = f.path("generated-b.cube");
    let a_bytes = "TITLE \"Generated A\"\nLUT_3D_SIZE 2\n".to_owned() + &"0.8 0.2 0.4\n".repeat(8);
    let b_bytes = "LUT_3D_SIZE 2\n".to_owned() + &"0.2 0.8 0.6\n".repeat(8);
    std::fs::write(&a, &a_bytes).unwrap();
    std::fs::write(&b, &b_bytes).unwrap();
    let a_path = ordinary_spelling(&std::fs::canonicalize(&a).unwrap());
    let b_path = ordinary_spelling(&std::fs::canonicalize(&b).unwrap());
    let a_modified = std::fs::metadata(&a).unwrap().modified().unwrap();
    let b_modified = std::fs::metadata(&b).unwrap().modified().unwrap();
    let clip = f.clip;
    let mut group = None;
    let mut child_id = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [64, 48];
        project.timeline.tracks[0].clips[0].source = ClipSource::Color([40, 80, 120, 255]);
        project.timeline.tracks[0].clips[0].audio.keep_pitch = false;
        project.timeline.add_track(1);
        let mut child = Timeline::with_tracks(1);
        child_id = Some(
            child
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Color([40, 80, 120, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[1].hidden = true;
        project.timeline.captions.add(
            Time::from_millis(1800),
            Time::from_millis(1900),
            "Retained caption".into(),
        );
    });
    let group = group.unwrap();
    let child_id = child_id.unwrap();
    f.app.set_selection(vec![clip]);
    f.app.state.playhead = Time(333);
    f.app.state.timeline.range = Some((Time(19), Time(777)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let initial = f.app.root_project().clone();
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
    let mut sequence = 1;
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let forged = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant: U64(99999),
        },
    );
    refuse(&mut f, &send, &replies, &forged, Code::NotFound);
    let grant_a = approve(&mut f, &send, &replies, &mut sequence, &a);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let create = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant: grant_a,
        },
    );
    let receipt = exchange(&mut f, &send, &replies, &create);
    let document = result(&receipt, clip, true);
    let mut expected = initial.clone();
    expected.timeline.tracks[0].clips[0].effects.lut = Some(LutFilter {
        path: a_path.clone(),
        strength: 1.0,
    });
    assert_eq!(f.app.root_project(), &expected);
    pixels(f.app.root_project(), [204, 51, 102, 255]);
    assert_eq!(exchange(&mut f, &send, &replies, &create), receipt);
    assert_eq!(grants(&mut f, &send, &replies, &mut sequence), None);
    let consumed = next(
        &mut sequence,
        Some(&document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant: grant_a,
        },
    );
    refuse(&mut f, &send, &replies, &consumed, Code::NotFound);
    let strength = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::SetClipLutStrength {
                clip: U64(clip.0),
                strength_ppm: U64(500000),
            }],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &strength).result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let a_half = f.app.root_project().clone();
    let grant_b = approve(&mut f, &send, &replies, &mut sequence, &b);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let replace = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant: grant_b,
        },
    );
    let receipt = exchange(&mut f, &send, &replies, &replace);
    let document = result(&receipt, clip, true);
    let mut b_half = a_half.clone();
    b_half.timeline.tracks[0].clips[0]
        .effects
        .lut
        .as_mut()
        .unwrap()
        .path = b_path.clone();
    assert_eq!(f.app.root_project(), &b_half);
    pixels(f.app.root_project(), [46, 142, 137, 255]);
    let saved = f.path("approved-lut.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &b_half);
    pixels(reopened.root_project(), [46, 142, 137, 255]);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one LUT Undo")
    };
    assert_eq!(f.app.root_project(), &a_half);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &replace), receipt);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &a_half);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &b_half);
    f.app.doc.editor.apply_root_untracked(|project| {
        let target = &mut project.timeline.tracks[0].clips[0];
        target.effects.lut.as_mut().unwrap().strength = f32::from_bits(0x7fc01234);
        target.audio.volume.value = f32::NAN;
    });
    let grant = approve(&mut f, &send, &replies, &mut sequence, &b);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant,
        },
    );
    result(&exchange(&mut f, &send, &replies, &equal), clip, false);
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .effects
            .lut
            .as_ref()
            .unwrap()
            .strength
            .to_bits(),
        0x7fc01234
    );
    assert_eq!(grants(&mut f, &send, &replies, &mut sequence), None);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0]
            .effects
            .lut
            .as_mut()
            .unwrap()
            .strength = 0.5;
        project.timeline.tracks[0].clips[0].audio.volume.value = 1.0;
    });
    assert_eq!(f.app.root_project(), &b_half);
    let grant = approve(&mut f, &send, &replies, &mut sequence, &b);
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant,
        },
    );
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    f.app.state.pending = None;
    let draft = crate::project_format::FormatDraft::from_project(f.app.root_project());
    f.app.state.project_format.draft = Some(draft);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant,
        },
    );
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    f.app.state.project_format.draft = None;
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant,
        },
    );
    result(&exchange(&mut f, &send, &replies, &equal), clip, false);
    // A different valid approved path still rolls back under ordinary root validation.
    f.app.doc.editor.apply_root_untracked(|project| {
        let mut bad = Clip::new(
            Time::ZERO,
            Time::ZERO,
            ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        bad.id = ClipId(99999);
        project.timeline.tracks[1].clips.push(bad);
    });
    let grant = approve(&mut f, &send, &replies, &mut sequence, &a);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let rollback = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant,
        },
    );
    refuse(&mut f, &send, &replies, &rollback, Code::InvalidEdit);
    assert_eq!(
        grants(&mut f, &send, &replies, &mut sequence),
        Some(grant),
        "failed publication does not consume the candidate"
    );
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[1]
            .clips
            .retain(|clip| clip.id != ClipId(99999));
    });
    crate::automation::tick(&mut f.app, &f.ctx);
    assert_eq!(
        grants(&mut f, &send, &replies, &mut sequence),
        None,
        "document edits revoke the old unused grant"
    );
    assert_eq!(f.app.root_project(), &b_half);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    let grant = approve(&mut f, &send, &replies, &mut sequence, &b);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(clip.0),
            grant,
        },
    );
    refuse(&mut f, &send, &replies, &equal, Code::Locked);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = false);
    crate::automation::cancel_lut(&mut f.app);
    assert!(f.app.doc.editor.focus(vec![group]));
    f.app.set_selection(vec![child_id]);
    let grant = approve(&mut f, &send, &replies, &mut sequence, &a);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let locked = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(child_id.0),
            grant,
        },
    );
    refuse(&mut f, &send, &replies, &locked, Code::Locked);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].locked = false);
    let grant = approve(&mut f, &send, &replies, &mut sequence, &a);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let nested = next(
        &mut sequence,
        Some(&read.document),
        Command::LutFromGrant {
            clip: U64(child_id.0),
            grant,
        },
    );
    result(&exchange(&mut f, &send, &replies, &nested), child_id, true);
    let mut nested_expected = b_half.clone();
    let ClipSource::Group(child) = &mut nested_expected.timeline.tracks[1].clips[0].source else {
        unreachable!()
    };
    child.timeline.tracks[0].clips[0].effects.lut = Some(LutFilter {
        path: a_path,
        strength: 1.0,
    });
    assert_eq!(
        f.app.root_project(),
        &nested_expected,
        "no root wrapper or other slot write"
    );
    let saved = f.path("nested-approved-lut.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &nested_expected
    );
    assert!(f.app.doc.editor.focus(vec![]));
    f.app.set_selection(vec![clip]);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    assert_eq!(std::fs::read(&a).unwrap(), a_bytes.as_bytes());
    assert_eq!(std::fs::read(&b).unwrap(), b_bytes.as_bytes());
    assert_eq!(
        std::fs::metadata(&a).unwrap().modified().unwrap(),
        a_modified
    );
    assert_eq!(
        std::fs::metadata(&b).unwrap().modified().unwrap(),
        b_modified
    );
    assert!(std::fs::OpenOptions::new().write(true).open(&a).is_err());
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
