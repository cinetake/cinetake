//! Existing Spotlight parameters through authenticated MCP and normal frames.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    AnnotationRegion, AnnotationRegionAmount, AnnotationRegionKind, DocumentRef, Edit, EditResult,
    Inspection,
};
use ct_model::{
    Annotation, ClipSource, Project,
    annotation::{AnnotationKind, EffectKind},
};

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: &DocumentRef, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = Some(document.clone());
    req.command = command;
    req
}
fn setting(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetAnnotationRegion {
            clip,
            amount: AnnotationRegionAmount::Ratio { ppm: U64(500_000) },
            feather_millipixels: U64(4000),
            ellipse: true,
        }],
    }
}
fn edited(reply: &Reply, clip: U64, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("annotation region edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![EditResult::SetAnnotationRegion { clip }]);
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    dimmed: bool,
) -> Inspection {
    let model = f.app.root_project().clone();
    let state = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &model);
    assert_eq!(history(f), state);
    let row = page
        .clips
        .iter()
        .find(|row| row.id == U64(f.clip.0))
        .unwrap();
    let Some(AnnotationRegion::Stored {
        kind,
        amount,
        feather,
        ellipse,
    }) = row.annotation_region.as_ref()
    else {
        panic!("saved existing region expected");
    };
    assert_eq!(*kind, AnnotationRegionKind::Spotlight);
    assert_eq!(
        amount.as_ref().unwrap().as_str(),
        if dimmed { "0.5" } else { "0" }
    );
    assert_eq!(
        feather.as_ref().unwrap().as_str(),
        if dimmed { "4" } else { "0" }
    );
    assert_eq!(*ellipse, dimmed);
    page
}
fn pixels(project: &Project, dimmed: bool) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    // Existing Spotlight draws black with alpha=(1-region_mask)*amount.
    // The centre is fully inside; corner17,13 is ~3.5px outside this ellipse,
    // fully outside even with feather4 (but inside its rectangle). No fringe.
    let dark = if dimmed {
        [80, 60, 40, 255]
    } else {
        [160, 120, 80, 255]
    };
    for ((x, y), expected) in [
        ((32usize, 24usize), [160, 120, 80, 255]),
        ((4, 4), dark),
        ((17, 13), dark),
    ] {
        let at = (y * 64 + x) * 4;
        let actual = &frame[at..at + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "spotlight ({x},{y}):{actual:?} versus{expected:?}"
        );
    }
    frame
}

#[test]
fn actual_mcp_annotation_spotlight_ratio_ellipse_read_noop_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated existing Spotlight", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = [160, 120, 80, 255];
            let mut annotation = Annotation::effect(EffectKind::Spotlight);
            annotation.size = [32.0, 24.0];
            let AnnotationKind::Effect(effect) = &mut annotation.kind else {
                panic!("existing region expected");
            };
            effect.amount = 0.0;
            effect.feather = 0.0;
            effect.ellipse = false;
            annotation.style.fill = Some([90, 100, 110, 255]);
            annotation.style.corner_radius = 7.0;
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Annotation(Box::new(annotation));
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Retained effect kind and paint".into());
            project
                .timeline
                .add_marker(Time::from_millis(200), "Retained marker");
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
    let before_frame = pixels(&before, false);
    let before_history = history(&f);
    let clip = U64(id.0);
    let mut expected = before.clone();
    let ClipSource::Annotation(annotation) = &mut expected.timeline.tracks[0].clips[0].source
    else {
        panic!("existing annotation expected");
    };
    let AnnotationKind::Effect(effect) = &mut annotation.kind else {
        panic!("existing region expected");
    };
    effect.amount = 0.5;
    effect.feather = 4.0;
    effect.ellipse = true;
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
    let page = inspect(&mut f, &send, &replies, &mut sequence, false);
    assert_eq!(history(&f), before_history);
    let set = req(&mut sequence, &page.document, setting(clip));
    let reply = exchange(&mut f, &send, &replies, &set);
    let document = edited(&reply, clip, true);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only existing region amount/feather/ellipse change"
    );
    let dimmed_frame = pixels(f.app.root_project(), true);
    assert_ne!(dimmed_frame, before_frame);
    let dimmed_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), reply);
    let noop = req(&mut sequence, &document, setting(clip));
    edited(&exchange(&mut f, &send, &replies, &noop), clip, false);
    assert_eq!(history(&f), dimmed_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence, true);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("region Undo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    assert_eq!(pixels(f.app.root_project(), false), before_frame);
    let page = inspect(&mut f, &send, &replies, &mut sequence, false);
    assert_eq!(page.document, document);
    let redo = req(&mut sequence, &page.document, Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(pixels(f.app.root_project(), true), dimmed_frame);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("annotation-region.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(pixels(reopened.root_project(), true), dimmed_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
