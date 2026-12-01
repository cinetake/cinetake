//! Absolute source-time freeze through authenticated MCP and the normal frame path.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    ClipFreezeRegion, ClipMaskShape, DocumentRef, Edit, EditResult, I64, Inspection,
};
use ct_media::{MediaWriter, RateControl, VideoSettings, WriterOptions};
use ct_model::{
    ClipSource, FrameRate, MediaId, MediaItem, Project, Speed,
    effects::{ColorAdjust, FreezeRegion, MaskShape},
};

fn video(f: &Fixture) -> (std::path::PathBuf, ct_model::MediaInfo) {
    let path = f.path("generated-three-colors.mkv");
    let settings = VideoSettings {
        encoder: "ffv1".into(),
        width: 32,
        height: 24,
        frame_rate: FrameRate::new(2, 1),
        rate: RateControl::Quality(0),
        keyframe_interval: Some(1),
        preset: None,
    };
    let options = WriterOptions {
        preserve_alpha: true,
        ..Default::default()
    };
    let mut writer =
        MediaWriter::create_with_options(&path, Some(&settings), None, &[], None, &options)
            .unwrap();
    for color in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
        writer.write_video(&color.repeat(32 * 24), 32, 24).unwrap();
    }
    writer.finish().unwrap();
    let info = ct_media::probe(&path).unwrap();
    assert!(!info.is_still_image);
    assert_eq!(info.video.len(), 1);
    assert_eq!(info.video[0].index, 0);
    assert_eq!(info.duration, Time::from_millis(1500));
    (path, info)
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
    let state = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &model);
    assert_eq!(history(f), state);
    page
}
fn req(sequence: &mut u64, document: &DocumentRef, command: Command) -> Request {
    let mut request = request(*sequence);
    *sequence += 1;
    request.document = Some(document.clone());
    request.command = command;
    request
}
fn batch(edit: Edit) -> Command {
    Command::EditBatch {
        operations: vec![edit],
    }
}
fn edited(reply: &Reply, changed: bool, result: EditResult) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("freeze edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn stored(page: &Inspection, clip: U64, present: bool) {
    let slot = page
        .clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .freeze_region
        .as_ref()
        .unwrap();
    if present {
        let ClipFreezeRegion::Finite {
            shape,
            rect,
            radius,
            feather,
            frame,
        } = slot
        else {
            panic!("saved freeze expected");
        };
        assert_eq!(*shape, ClipMaskShape::Rectangle);
        assert_eq!(rect.each_ref().map(|v| v.as_str()), ["0", "0", "0.5", "1"]);
        assert_eq!([radius.as_str(), feather.as_str()], ["0", "0"]);
        assert_eq!(*frame, I64(0));
    } else {
        assert_eq!(slot, &ClipFreezeRegion::None {});
    }
}
fn pixels(project: &Project, frozen: bool) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(2375), [32, 24], None).unwrap();
    assert_eq!(frame.len(), 32 * 24 * 4);
    // Source_in0.5s + (2.375s - start2s)*speed2 = source1.25s, blue.
    // Explicit freeze source0 is red, not the trim's green source0.5s. No edges.
    for (x, expected) in [
        (
            8usize,
            if frozen {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            },
        ),
        (24, [0, 0, 255, 255]),
    ] {
        let at = (12 * 32 + x) * 4;
        let actual = &frame[at..at + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "freeze ({x},12): {actual:?} versus {expected:?}"
        );
    }
}

#[test]
fn actual_mcp_freeze_absolute_source_zero_after_trim_and_speed_read_retry_clear_undo_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    let (path, info) = video(&f);
    let source_bytes = std::fs::read(&path).unwrap();
    let saved_path = path.clone();
    f.app
        .edit("Generated source-clock freeze fixture", |project| {
            project.settings.canvas = [32, 24];
            project.settings.background = [0, 0, 0, 255];
            let length = info.duration;
            project.media.push(MediaItem {
                id: MediaId(1),
                name: "Generated red green blue".into(),
                path: saved_path,
                info,
                cursor: None,
                provenance: None,
            });
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            };
            clip.start = Time::from_millis(2000);
            clip.duration = Time::from_millis(500);
            clip.source_in = Time::from_millis(500);
            clip.source_len = Some(length);
            clip.speed = Speed::from_ppm(2_000_000);
            clip.name = Some("Retained source-clock metadata".into());
            clip.effects.color = Some(ColorAdjust::NEUTRAL);
            project
                .timeline
                .add_marker(Time::from_millis(2100), "Retained marker");
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![id]);
    f.app.state.playhead = Time::from_millis(2333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(2100), Time::from_millis(2400)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    pixels(&before, false);
    let initial_history = history(&f);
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
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, false);
    assert_eq!(history(&f), initial_history);
    let set = batch(Edit::SetClipFreezeRegion {
        clip,
        shape: ClipMaskShape::Rectangle,
        left_ppm: U64(0),
        top_ppm: U64(0),
        width_ppm: U64(500_000),
        height_ppm: U64(1_000_000),
        radius_millipixels: U64(0),
        feather_millipixels: U64(0),
        frame: I64(0),
    });
    let set_request = req(&mut sequence, &page.document, set.clone());
    let set_reply = exchange(&mut f, &send, &replies, &set_request);
    let document = edited(&set_reply, true, EditResult::SetClipFreezeRegion { clip });
    let mut expected = before.clone();
    expected.timeline.tracks[0].clips[0].effects.freeze = Some(FreezeRegion {
        shape: MaskShape::Rectangle,
        rect: [0.0, 0.0, 0.5, 1.0],
        radius: 0.0,
        feather: 0.0,
        frame: Time::ZERO,
    });
    assert_eq!(f.app.root_project(), &expected);
    pixels(f.app.root_project(), true);
    let frozen_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set_request), set_reply);
    let noop = req(&mut sequence, &document, set);
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::SetClipFreezeRegion { clip },
    );
    assert_eq!(history(&f), frozen_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, true);
    let clear = req(
        &mut sequence,
        &page.document,
        batch(Edit::ClearClipFreezeRegion { clip }),
    );
    let clear_reply = exchange(&mut f, &send, &replies, &clear);
    let document = edited(
        &clear_reply,
        true,
        EditResult::ClearClipFreezeRegion { clip },
    );
    assert_eq!(f.app.root_project(), &before);
    pixels(f.app.root_project(), false);
    let clear_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), clear_reply);
    let noop = req(
        &mut sequence,
        &document,
        batch(Edit::ClearClipFreezeRegion { clip }),
    );
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::ClearClipFreezeRegion { clip },
    );
    assert_eq!(history(&f), clear_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, false);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("Clear Undo expected");
    };
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), frozen_history.1);
    let redo = req(&mut sequence, &document, Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("Clear Redo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    let undo = req(&mut sequence, &document, Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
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
    assert_eq!(f.app.root_project().media[0].path, path);
    assert_eq!(std::fs::read(&path).unwrap(), source_bytes);
    let saved = f.path("freeze-source-clock.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    pixels(reopened.root_project(), true);
    assert_eq!(std::fs::read(&path).unwrap(), source_bytes);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
