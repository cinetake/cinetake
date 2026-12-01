//! Existing assigned LUT strength and removal through the actual authenticated MCP.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{ClipLut, DocumentRef, Edit, EditResult, Inspection};
use ct_model::{
    ClipSource, Project,
    effects::{ColorAdjust, LutFilter},
};

const CUBE: &str = "TITLE \"Generated constant look\"\nLUT_3D_SIZE 2\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n0.8 0.2 0.4\n0.8 0.2 0.4\n0.8 0.2 0.4\n0.8 0.2 0.4\n0.8 0.2 0.4\n0.8 0.2 0.4\n0.8 0.2 0.4\n0.8 0.2 0.4\n";

fn next(sequence: &mut u64, document: &DocumentRef, edit: Edit) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = Some(document.clone());
    req.command = Command::EditBatch {
        operations: vec![edit],
    };
    req
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let model = f.app.root_project().clone();
    let saved_history = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &model);
    assert_eq!(history(f), saved_history);
    page
}
fn stored(page: &Inspection, clip: U64, strength: Option<&str>) {
    let value = page
        .clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .lut
        .as_ref()
        .unwrap();
    if let Some(expected) = strength {
        let ClipLut::Finite { strength } = value else {
            panic!("saved finite LUT strength expected");
        };
        assert_eq!(strength.as_str(), expected);
    } else {
        assert_eq!(value, &ClipLut::None {});
    }
    let json = serde_json::to_value(value).unwrap();
    assert!(
        json.get("path").is_none(),
        "readback does not expose the assigned resource path"
    );
}
fn edited(reply: &Reply, changed: bool, result: EditResult) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("LUT edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn expected(source: &Project, strength: Option<f32>) -> Project {
    let mut project = source.clone();
    let slot = &mut project.timeline.tracks[0].clips[0].effects.lut;
    if let Some(strength) = strength {
        slot.as_mut().unwrap().strength = strength;
    } else {
        *slot = None;
    }
    project
}
fn pixels(project: &Project, expected: [u8; 4]) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    // All eight authored LUT vertices are constant [0.8,0.2,0.4]. The existing
    // RGBA8 LUT loader rounds those to [204,51,102]. Mixing source [40,80,120]
    // gives [122,66,111] at half strength; no edge, alpha or codec oracle.
    for (x, y) in [(16usize, 12usize), (48, 36)] {
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "LUT ({x},{y}): {actual:?} versus {expected:?}"
        );
    }
}

#[test]
fn actual_mcp_assigned_lut_strength_read_zero_one_retry_clear_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    let path = f.path("generated-tiny.cube");
    std::fs::write(&path, CUBE.as_bytes()).unwrap();
    let assigned_path = path.clone();
    f.app
        .edit("Generated assigned LUT source", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = [0, 0, 0, 255];
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Color([40, 80, 120, 255]);
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Unchanged assigned LUT metadata".into());
            clip.effects.color = Some(ColorAdjust::NEUTRAL);
            clip.effects.lut = Some(LutFilter {
                path: assigned_path,
                strength: 0.5,
            });
            clip.audio.volume.set_at(Time::from_millis(250), 0.75, true);
            clip.audio.fade_in = Time::from_millis(100);
            project
                .timeline
                .add_marker(Time::from_millis(200), "Unchanged marker");
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![id]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    pixels(&before, [122, 66, 111, 255]);
    let clip = U64(id.0);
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
    let mut sequence = 1;
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some("0.5"));
    assert_eq!(history(&f), before_history);
    let zero = next(
        &mut sequence,
        &page.document,
        Edit::SetClipLutStrength {
            clip,
            strength_ppm: U64(0),
        },
    );
    let document = edited(
        &exchange(&mut f, &send, &replies, &zero),
        true,
        EditResult::SetClipLutStrength { clip },
    );
    assert_eq!(f.app.root_project(), &expected(&before, Some(0.0)));
    pixels(f.app.root_project(), [40, 80, 120, 255]);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some("0"));
    assert_eq!(page.document, document);
    let set = next(
        &mut sequence,
        &page.document,
        Edit::SetClipLutStrength {
            clip,
            strength_ppm: U64(1_000_000),
        },
    );
    let set_reply = exchange(&mut f, &send, &replies, &set);
    let document = edited(&set_reply, true, EditResult::SetClipLutStrength { clip });
    let full = expected(&before, Some(1.0));
    assert_eq!(f.app.root_project(), &full);
    pixels(f.app.root_project(), [204, 51, 102, 255]);
    let full_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), set_reply);
    let noop = next(
        &mut sequence,
        &document,
        Edit::SetClipLutStrength {
            clip,
            strength_ppm: U64(1_000_000),
        },
    );
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::SetClipLutStrength { clip },
    );
    assert_eq!(history(&f), full_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some("1"));
    let clear = next(&mut sequence, &page.document, Edit::ClearClipLut { clip });
    let clear_reply = exchange(&mut f, &send, &replies, &clear);
    let document = edited(&clear_reply, true, EditResult::ClearClipLut { clip });
    let absent = expected(&before, None);
    assert_eq!(f.app.root_project(), &absent);
    pixels(f.app.root_project(), [40, 80, 120, 255]);
    let clear_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), clear_reply);
    let noop = next(&mut sequence, &document, Edit::ClearClipLut { clip });
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::ClearClipLut { clip },
    );
    assert_eq!(history(&f), clear_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, None);
    let mut undo = request(sequence);
    sequence += 1;
    undo.document = Some(page.document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Clear Undo expected");
    };
    assert_eq!(f.app.root_project(), &full);
    assert_eq!(f.app.doc.editor.undo_id(), full_history.1);
    let mut redo = request(sequence);
    sequence += 1;
    redo.document = Some(document);
    redo.command = Command::Redo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("Clear Redo expected");
    };
    assert_eq!(f.app.root_project(), &absent);
    let mut undo = request(sequence);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &full);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .effects
            .lut
            .as_ref()
            .unwrap()
            .path,
        path
    );
    assert_eq!(std::fs::read(&path).unwrap(), CUBE.as_bytes());
    let saved = f.path("assigned-lut-strength.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &full);
    pixels(reopened.root_project(), [204, 51, 102, 255]);
    assert_eq!(std::fs::read(&path).unwrap(), CUBE.as_bytes());
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
