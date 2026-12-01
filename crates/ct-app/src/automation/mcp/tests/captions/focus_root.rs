//! Actual authenticated navigation uses the same GroupTabs/source-ownership route.
use super::*;
use crate::automation::protocol::{DocumentRef, Inspection};
use ct_model::{Clip, ClipSource, Group, MediaId, MediaItem, Timeline};

pub(super) fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
}
pub(super) fn fresh(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: u64,
) -> Inspection {
    let mut req = request(sequence);
    req.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(page) = exchange(f, send, replies, &req).result.unwrap() else {
        panic!("current view reference expected")
    };
    page
}
fn focus(sequence: u64, document: &DocumentRef) -> Request {
    let mut req = request(sequence);
    req.document = Some(document.clone());
    req.command = Command::FocusRoot {};
    req
}
fn history(f: &Fixture) -> (Option<u64>, Option<u64>, bool, u64) {
    (
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    )
}

#[test]
fn actual_mcp_focus_root_restores_local_view_pauses_and_keeps_source_revocation_sticky() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let source = f.path("declared-navigation-source.bin");
    let bytes =
        b"Generated metadata-only source-choice ownership fixture, not a native decode claim.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let media = MediaId(901);
    let mut group = None;
    let mut child_clip = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        project.media.push(MediaItem {
            id: media,
            path: source.clone(),
            name: "Declared navigation source".into(),
            cursor: None,
            info: ct_model::MediaInfo {
                duration: Time::from_millis(2000),
                container: "declared controller fixture".into(),
                video: Vec::new(),
                audio: [2, 7]
                    .into_iter()
                    .map(|index| ct_model::media::AudioStreamInfo {
                        index,
                        sample_rate: 16000,
                        channels: 1,
                        codec: "declared-only".into(),
                        bit_rate: None,
                        title: None,
                    })
                    .collect(),
                file_size: bytes.len() as u64,
                is_still_image: false,
            },
            provenance: None,
        });
        let mut child = Timeline::with_tracks(1);
        child_clip = Some(
            child
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Media {
                            media,
                            video_stream: None,
                            audio_stream: Some(2),
                        },
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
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
    });
    let group = group.unwrap();
    let child_clip = child_clip.unwrap();
    f.app.media.reset_for(f.app.doc.root_project());
    f.app.set_selection(vec![root_clip]);
    let root_time = Time::from_millis(1500) + Time(7);
    let root_range = Some((Time::from_millis(250), Time::from_millis(750)));
    f.app.state.playhead = root_time;
    f.app.state.timeline.range = root_range;
    let original = f.app.root_project().clone();
    let h = history(&f);
    let owner = f.app.doc.editor.owner();
    let instance = f.app.doc.instance_id();
    crate::ui::groups::open(&mut f.app, group);
    f.app.set_selection(vec![child_clip]);
    f.app.state.playhead = Time(101);
    f.app.state.timeline.range = Some((Time(17), Time(51)));
    let held = crate::ui::audio_stream::Request::capture(&f.app)
        .expect("existing declared source-choice authority");
    f.app.player.play();
    f.app.state.preview_time = Some(Time(41));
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
            .contains(&json!("focus_root"))
    );
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["command"]["const"] == "focus_root")
        .unwrap();
    assert_eq!(rule["then"]["required"], json!(["command"]));
    assert_eq!(rule["then"]["additionalProperties"], false);
    let child = fresh(&mut f, &send, &replies, 1);
    assert_eq!(child.document.focus, vec![U64(group.0)]);
    let mut malformed = call(101, &focus(2, &child.document));
    malformed["params"]["arguments"]["command"]["path"] = json!([]);
    send.send(lines(&[malformed])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    assert_eq!(f.app.doc.editor.path(), &[group]);
    assert_eq!(history(&f), h);
    let back = focus(2, &child.document);
    let changed = exchange(&mut f, &send, &replies, &back);
    let Outcome::FocusChanged {
        document,
        changed: true,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("ordinary root navigation expected")
    };
    let document = document.clone();
    assert!(document.focus.is_empty());
    assert_ne!(document, child.document);
    assert!(f.app.doc.editor.path().is_empty());
    assert!(!f.app.player.is_playing());
    assert!(f.app.state.preview_time.is_none());
    assert_eq!(f.app.state.selection, vec![root_clip]);
    assert_eq!(f.app.state.playhead, root_time);
    assert_eq!(f.app.state.timeline.range, root_range);
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(f.app.doc.instance_id(), instance);
    // Reopen the same child through the ordinary UI route. Even with identical
    // numeric ClipIds/metadata, an old popup/source action must not resurrect.
    crate::ui::groups::open(&mut f.app, group);
    assert_eq!(f.app.state.selection, vec![child_clip]);
    assert!(!held.execute(&mut f.app, 7));
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), h);
    f.app.player.play();
    let current_time = f.app.state.playhead;
    assert_eq!(
        exchange(&mut f, &send, &replies, &back),
        changed,
        "retry reuses the old receipt, not navigation"
    );
    assert_eq!(f.app.doc.editor.path(), &[group]);
    assert!(f.app.player.is_playing());
    assert_eq!(f.app.state.playhead, current_time);
    let child = fresh(&mut f, &send, &replies, 3);
    let back = focus(4, &child.document);
    let Outcome::FocusChanged {
        document,
        changed: true,
    } = exchange(&mut f, &send, &replies, &back).result.unwrap()
    else {
        panic!("fresh navigation expected")
    };
    assert_eq!(f.app.state.selection, vec![root_clip]);
    assert_eq!(f.app.state.playhead, root_time);
    assert_eq!(f.app.state.timeline.range, root_range);
    f.app.player.play();
    f.app.state.preview_time = Some(Time(13));
    let noop = focus(5, &document);
    assert_eq!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::FocusChanged {
            document: document.clone(),
            changed: false
        })
    );
    assert!(f.app.player.is_playing());
    assert_eq!(f.app.state.preview_time, Some(Time(13)));
    assert_eq!(f.app.state.selection, vec![root_clip]);
    assert_eq!(f.app.state.playhead, root_time);
    assert_eq!(f.app.state.timeline.range, root_range);
    let stale = focus(6, &child.document);
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert!(f.app.player.is_playing());
    assert_eq!(f.app.state.preview_time, Some(Time(13)));
    let root = fresh(&mut f, &send, &replies, 7);
    assert_eq!(root.document, document);
    assert!(root.document.focus.is_empty());
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), h);
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    // Join the three new features on this same authenticated MCP connection:
    // ordinary root restoration -> explicit selection -> fresh raw readback.
    for (sequence, ids) in [(8, Vec::new()), (10, vec![U64(root_clip.0)])] {
        let mut select = request(sequence);
        select.document = Some(document.clone());
        select.command = Command::SelectClips { clips: ids.clone() };
        assert_eq!(
            exchange(&mut f, &send, &replies, &select).result,
            Ok(Outcome::SelectionChanged {
                document: document.clone(),
                changed: true
            })
        );
        let selected = fresh(&mut f, &send, &replies, sequence + 1);
        assert_eq!(selected.document, document);
        assert_eq!(selected.selected_clips, ids);
        assert!(!selected.selection_truncated);
        let summary = selected.selection.as_ref().expect("new selection metadata");
        assert_eq!(summary.clip_count, U64(ids.len() as u64));
        assert_eq!(
            summary.caption,
            crate::automation::protocol::SelectionCaption::None
        );
        assert_eq!(f.app.root_project(), &original);
        assert_eq!(history(&f), h);
    }
    assert_eq!(f.app.state.selection, vec![root_clip]);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
