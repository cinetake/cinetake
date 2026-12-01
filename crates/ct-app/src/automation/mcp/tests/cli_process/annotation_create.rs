//! Opt-in packaged console annotation authoring through the retained child harness.
use super::*;
use crate::automation::protocol::{
    AnnotationCreateKind, AnnotationCreateShape, AnnotationGeometry, AnnotationPaint,
    CaptionBackground, DocumentRef, Inspection,
};
use ct_model::{ClipId, ClipSource, Project, Time};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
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
fn inspect(console: &mut Console, f: &mut Fixture, sequence: &mut u64) -> Inspection {
    let project = f.app.root_project().clone();
    let state = history(f);
    let req = next(
        sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = console
        .exchange(f, 100 + req.sequence.0 as i64, &req)
        .result
        .unwrap()
    else {
        panic!("packaged console inspection expected");
    };
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(history(f), state);
    page
}

#[test]
#[ignore = "requires CT_MCP_TEST_CLI pointing to the explicitly admitted packaged console binary"]
fn actual_console_mcp_annotation_create_configure_read_save_retry_undo_and_eof_retirement() {
    let mut f = Fixture::new();
    f.app
        .edit("Generated explicit free annotation track", |project| {
            project.timeline.add_track(1);
            Ok(())
        })
        .unwrap();
    let before = f.app.root_project().clone();
    let track = U64(before.timeline.tracks[1].id.0);
    assert!(!before.timeline.tracks[1].magnetic && !before.timeline.tracks[1].locked);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let (pipe, token) = f.credentials();
    let mut console = Console::start(Some(&pipe), Some(&token));
    for message in ready() {
        console.send(message);
    }
    assert_eq!(
        console.receive(&mut f)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut sequence = 1;
    let initial = inspect(&mut console, &mut f, &mut sequence);
    let create = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![Edit::AddAnnotation {
                track,
                start: I64(Time::from_millis(2000).0),
                duration: I64(Time::from_millis(1000).0),
                kind: AnnotationCreateKind::Shape {
                    shape: AnnotationCreateShape::Rectangle,
                },
            }],
        },
    );
    let create_reply = console.exchange(&mut f, 2, &create);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = create_reply.result.clone().unwrap()
    else {
        panic!("packaged console creation expected");
    };
    let [EditResult::AddAnnotation { clip }] = operations.as_slice() else {
        panic!("created clip ID must be returned");
    };
    let id = *clip;
    let created = f.app.root_project().clone();
    let create_history = history(&f);
    let page = inspect(&mut console, &mut f, &mut sequence);
    assert_eq!(page.document, document);
    let row = page.clips.iter().find(|row| row.id == id).unwrap();
    assert_eq!(
        (row.track, row.start, row.duration),
        (
            track,
            I64(Time::from_millis(2000).0),
            I64(Time::from_millis(1000).0)
        )
    );
    let config = next(
        &mut sequence,
        Some(&page.document),
        Command::EditBatch {
            operations: vec![
                Edit::SetAnnotationFill {
                    clip: id,
                    fill: CaptionBackground::Rgba([220, 40, 60, 255]),
                },
                Edit::SetAnnotationSize {
                    clip: id,
                    width_millipixels: U64(32_000),
                    height_millipixels: U64(24_000),
                },
            ],
        },
    );
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = console.exchange(&mut f, 4, &config).result.unwrap()
    else {
        panic!("returned-ID configuration expected");
    };
    assert_eq!(
        operations,
        vec![
            EditResult::SetAnnotationFill { clip: id },
            EditResult::SetAnnotationSize { clip: id }
        ]
    );
    let mut expected = created.clone();
    let at = expected.timeline.find(ClipId(id.0)).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut expected.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!("created annotation must persist");
    };
    annotation.style.fill = Some([220, 40, 60, 255]);
    annotation.size = [32.0, 24.0];
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        f.app.root_project().timeline.tracks[0],
        before.timeline.tracks[0]
    );
    let page = inspect(&mut console, &mut f, &mut sequence);
    assert_eq!(page.document, document);
    let row = page.clips.iter().find(|row| row.id == id).unwrap();
    let Some(AnnotationPaint::Stored { fill, .. }) = row.annotation_paint.as_ref() else {
        panic!("packaged read must include saved fill");
    };
    assert_eq!(*fill, CaptionBackground::Rgba([220, 40, 60, 255]));
    let Some(AnnotationGeometry::Stored { size, .. }) = row.annotation_geometry.as_ref() else {
        panic!("packaged read must include saved size");
    };
    assert_eq!(
        size.each_ref().map(|v| v.as_ref().unwrap().as_str()),
        ["32", "24"]
    );
    let configured_history = history(&f);
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![Edit::SetAnnotationFill {
                clip: id,
                fill: CaptionBackground::None,
            }],
        },
    );
    assert_eq!(
        console.exchange(&mut f, 6, &stale).result.unwrap_err().code,
        Code::StaleDocument
    );
    assert_eq!(console.exchange(&mut f, 7, &create), create_reply);
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), configured_history);
    let saved = f.path("packaged-console-annotation.ctproj");
    crate::automation::grant_save(&mut f.app, saved.clone());
    assert!(f.app.automation.view().error.is_none());
    let grants = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        save: Some(grant), ..
    } = console.exchange(&mut f, 8, &grants).result.unwrap()
    else {
        panic!("explicit owned save grant expected");
    };
    let save = next(
        &mut sequence,
        Some(&page.document),
        Command::SaveAs { grant },
    );
    let saved_reply = console.exchange(&mut f, 9, &save);
    let Outcome::Saved { document } = saved_reply.result.clone().unwrap() else {
        panic!("packaged SaveAs expected");
    };
    assert_eq!(Project::load(&saved).unwrap(), expected);
    assert!(!f.app.doc.is_dirty());
    let saved_bytes = std::fs::read(&saved).unwrap();
    assert_eq!(console.exchange(&mut f, 10, &save), saved_reply);
    assert_eq!(std::fs::read(&saved).unwrap(), saved_bytes);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = console.exchange(&mut f, 11, &undo).result.unwrap()
    else {
        panic!("configuration is one ordinary Undo");
    };
    assert_eq!(f.app.root_project(), &created);
    assert_eq!(f.app.doc.editor.undo_id(), create_history.1);
    assert_eq!(std::fs::read(&saved).unwrap(), saved_bytes);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        console.exchange(&mut f, 12, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert!(console.finish(&mut f, 0).is_empty());
    let began = std::time::Instant::now();
    while f.app.automation.view().enabled {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(began.elapsed() < std::time::Duration::from_secs(5));
        thread::sleep(std::time::Duration::from_millis(2));
    }
    f.close();
}
