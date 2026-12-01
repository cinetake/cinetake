//! Actual authenticated open-only review from UI-approved generated effect input.
//! Genuine local GPU Preview/Apply belongs to the bridge's separate widget case.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::{protocol::DocumentRef, runtime::ColorEffectInputState};
use ct_model::{ClipSource, FrameRate, MediaId, MediaItem};
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn command(clip: U64, grant: U64) -> Command {
    Command::ReviewColorEffectFromGrant { clip, grant }
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool, u64) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    )
}
fn current(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> DocumentRef {
    let document = fresh(f, send, replies, *sequence).document;
    *sequence += 1;
    document
}
fn grants(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Option<U64> {
    let req = next(sequence, None, Command::Grants {});
    let Outcome::Grants {
        color_effect,
        project: None,
        media: None,
        ..
    } = exchange(f, send, replies, &req).result.unwrap()
    else {
        panic!("distinct color review grant")
    };
    color_effect
}
fn approve(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    path: &Path,
) -> U64 {
    crate::automation::choose_color_effect(&mut f.app, path.to_owned());
    let start = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
    }
    let view = f.app.automation.view().color_effect_input.unwrap();
    assert_eq!(view.state, ColorEffectInputState::Review);
    assert_eq!(view.name.as_deref(), Some("Generated review effect"));
    assert_eq!(view.author.as_deref(), Some("Generated fixture"));
    assert_eq!(view.license.as_deref(), Some("CC0-1.0"));
    assert_eq!(
        grants(f, send, replies, sequence),
        None,
        "parsed metadata alone does not approve review authority"
    );
    crate::automation::approve_color_effect(&mut f.app);
    assert_eq!(
        f.app.automation.view().color_effect_input.unwrap().state,
        ColorEffectInputState::Ready
    );
    grants(f, send, replies, sequence).unwrap()
}
fn setup(f: &mut Fixture) -> std::path::PathBuf {
    let video = f.path("generated-moving-review.mkv");
    let package = f.path("generated-review.ctfx");
    let settings = ct_media::VideoSettings {
        encoder: "ffv1".into(),
        width: 16,
        height: 16,
        frame_rate: FrameRate::new(2, 1),
        rate: ct_media::RateControl::Quality(0),
        keyframe_interval: None,
        preset: None,
    };
    let mut writer = ct_media::MediaWriter::create(&video, Some(&settings), None, &[]).unwrap();
    for color in [
        [200, 80, 40, 255],
        [40, 160, 80, 255],
        [200, 80, 40, 255],
        [40, 160, 80, 255],
    ] {
        let rgba: Vec<u8> = (0..256).flat_map(|_| color).collect();
        writer.write_video(&rgba, 16, 16).unwrap();
    }
    writer.finish().unwrap();
    let info = ct_media::probe(&video).unwrap();
    assert_eq!(info.video.len(), 1);
    let stream = info.video[0].index;
    assert!(info.duration > Time::ZERO);
    std::fs::write(&package,br#"{"version":1,"profile":"clip-color-v1","name":"Generated review effect","author":"Generated fixture","license":"CC0-1.0","expression":"vec3f(rgb.r*p.x,rgb.g,rgb.b)","parameters":[{"id":"strength","label":"Strength","min":0,"default":0.5,"max":1}],"required_capabilities":["clip-color"]}"#).unwrap();
    let duration = info.duration;
    f.app
        .edit("Generated ordinary moving review receiver", |project| {
            project.settings.canvas = [16, 16];
            project.media.push(MediaItem {
                id: MediaId(901),
                path: video,
                name: "Generated moving picture".into(),
                info,
                cursor: None,
                provenance: None,
            });
            let clip = &mut project.timeline.tracks[0].clips[0];
            clip.source = ClipSource::Media {
                media: MediaId(901),
                video_stream: Some(stream),
                audio_stream: None,
            };
            clip.source_len = Some(duration);
            clip.duration = duration;
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(500);
    f.app.player.seek(Time::from_millis(500));
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(1500)));
    package
}
type ReviewConnection = (
    mpsc::SyncSender<Vec<u8>>,
    mpsc::Receiver<Vec<u8>>,
    mpsc::Receiver<io::Result<()>>,
);
fn connect(f: &mut Fixture) -> ReviewConnection {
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
        answer(f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    (send, replies, completion)
}
fn unchanged(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    let model = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(f);
    let owner = f.app.doc.editor.owner();
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
        f.app.has_open_live_edit(),
        f.app.state.pending.is_some(),
    );
    let reply = exchange(f, send, replies, req);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), model);
    assert_eq!(history(f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range,
            f.app.has_open_live_edit(),
            f.app.state.pending.is_some()
        ),
        ui
    );
    reply
}
fn opened(reply: &Reply, clip: U64) -> DocumentRef {
    let Outcome::ColorEffectReviewOpened {
        document,
        clip: actual,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("opened, not applied")
    };
    assert_eq!(*actual, clip);
    document.clone()
}

#[test]
fn actual_mcp_retained_effect_opens_only_once_preserves_model_guards_stamps_and_retry_after_close_undo()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let package = setup(&mut f);
    let package_bytes = std::fs::read(&package).unwrap();
    let modified = std::fs::metadata(&package).unwrap().modified().unwrap();
    let clip = U64(f.clip.0);
    let (send, replies, completion) = connect(&mut f);
    let mut sequence = 1;
    let mut document = current(&mut f, &send, &replies, &mut sequence);
    let grant = approve(&mut f, &send, &replies, &mut sequence, &package);
    let missing = next(&mut sequence, None, command(clip, grant));
    assert_eq!(
        unchanged(&mut f, &send, &replies, &missing)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(grants(&mut f, &send, &replies, &mut sequence), Some(grant));
    f.app.set_selection(Vec::new());
    let selection = next(&mut sequence, Some(&document), command(clip, grant));
    assert_eq!(
        unchanged(&mut f, &send, &replies, &selection)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    f.app.set_selection(vec![f.clip]);
    assert!(!f.app.custom_color.is_open());
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    document = current(&mut f, &send, &replies, &mut sequence);
    let locked = next(&mut sequence, Some(&document), command(clip, grant));
    assert_eq!(
        unchanged(&mut f, &send, &replies, &locked)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    let locked_document = document.clone();
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = false);
    document = current(&mut f, &send, &replies, &mut sequence);
    let stale = next(&mut sequence, Some(&locked_document), command(clip, grant));
    assert_eq!(
        unchanged(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(grants(&mut f, &send, &replies, &mut sequence), None);
    let grant = approve(&mut f, &send, &replies, &mut sequence, &package);
    for live in [false, true] {
        if live {
            let undo = f.app.doc.editor.undo_id();
            f.app
                .reopen_live_edit(undo, "Effect review cannot finish this human gesture");
        } else {
            f.app.state.pending = Some(crate::app::Pending::Quit);
        }
        let busy = next(&mut sequence, Some(&document), command(clip, grant));
        assert_eq!(
            unchanged(&mut f, &send, &replies, &busy)
                .result
                .unwrap_err()
                .code,
            Code::Busy
        );
        assert!(!f.app.custom_color.is_open());
        assert_eq!(grants(&mut f, &send, &replies, &mut sequence), Some(grant));
        if live {
            assert!(f.app.has_open_live_edit());
            f.app.finish_live_edit();
        } else {
            assert!(f.app.state.pending.is_some());
            f.app.state.pending = None;
        }
    }
    let original = f.app.root_project().clone();
    let before = history(&f);
    let open_req = next(&mut sequence, Some(&document), command(clip, grant));
    let reply = unchanged(&mut f, &send, &replies, &open_req);
    document = opened(&reply, clip);
    assert!(f.app.custom_color.is_open());
    assert!(
        f.app.project().timeline.tracks[0].clips[0]
            .effects
            .custom_color
            .is_none()
    );
    assert_eq!(history(&f), before);
    assert_eq!(grants(&mut f, &send, &replies, &mut sequence), None);
    assert_eq!(unchanged(&mut f, &send, &replies, &open_req), reply);
    assert!(f.app.custom_color.is_open());
    // A real selection change is local human cancellation, never service Apply.
    f.app.set_selection(Vec::new());
    assert!(!f.app.custom_color.is_open());
    f.app.set_selection(vec![f.clip]);
    assert_eq!(unchanged(&mut f, &send, &replies, &open_req), reply);
    assert!(
        !f.app.custom_color.is_open(),
        "receipt cannot reopen a closed review"
    );
    let consumed = next(&mut sequence, Some(&document), command(clip, grant));
    assert_eq!(
        unchanged(&mut f, &send, &replies, &consumed)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    // This Undo reverses generated receiver setup; the review acknowledgment itself
    // added no history and never installed an effect without human Preview/Apply.
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document: after,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("ordinary Undo")
    };
    document = after;
    assert!(matches!(
        f.app.project().timeline.tracks[0].clips[0].source,
        ClipSource::Color(_)
    ));
    assert_eq!(unchanged(&mut f, &send, &replies, &open_req), reply);
    assert!(!f.app.custom_color.is_open());
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    let Outcome::History { changed: true, .. } =
        exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("ordinary Redo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(std::fs::read(&package).unwrap(), package_bytes);
    assert_eq!(
        std::fs::metadata(&package).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}

#[test]
fn actual_mcp_owned_effect_review_retires_on_disable_disconnect_and_observed_editor_replacement() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for mode in 0..3 {
        let mut f = Fixture::new();
        let package = setup(&mut f);
        let clip = U64(f.clip.0);
        let (send, replies, completion) = connect(&mut f);
        let mut sequence = 1;
        let document = current(&mut f, &send, &replies, &mut sequence);
        let grant = approve(&mut f, &send, &replies, &mut sequence, &package);
        let req = next(&mut sequence, Some(&document), command(clip, grant));
        opened(&unchanged(&mut f, &send, &replies, &req), clip);
        assert!(f.app.custom_color.is_open());
        let model = serde_json::to_vec(f.app.root_project()).unwrap();
        let h = history(&f);
        match mode {
            0 => {
                crate::automation::disable(&mut f.app);
                assert!(
                    !f.app.custom_color.is_open(),
                    "Disable synchronously clears only owned review"
                );
                drop(send);
            }
            1 => {
                drop(send);
                f.pump(|| completion.try_recv().ok()).unwrap();
                let start = Instant::now();
                while f.app.custom_color.is_open() {
                    crate::automation::tick(&mut f.app, &f.ctx);
                    assert!(start.elapsed() < Duration::from_secs(10));
                    thread::sleep(Duration::from_millis(2));
                }
                assert!(!f.app.automation.view().enabled);
            }
            _ => {
                let replacement = f.app.doc.editor.clone();
                f.app.doc.editor = replacement;
                send.send(lines(&[call(100, &req)])).unwrap();
                let refused = answer(&mut f, &replies);
                assert_eq!(refused["result"]["isError"], true);
                assert!(refused["result"].get("structuredContent").is_none());
                assert!(!f.app.custom_color.is_open());
                assert!(!f.app.automation.view().enabled);
                drop(send);
            }
        }
        assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), model);
        assert_eq!(history(&f), h);
        if mode != 1 {
            f.pump(|| completion.try_recv().ok()).unwrap();
        }
        f.join_worker();
        f.close_retaining_inputs();
    }
}
