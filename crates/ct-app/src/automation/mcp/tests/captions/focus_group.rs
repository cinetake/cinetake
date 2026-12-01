//! One actual authenticated local Group entry route, with no FocusRoot dependency.
use super::*;
use crate::automation::protocol::{DocumentRef, Inspection};
use ct_model::{Clip, ClipSource, Group, MediaId, MediaItem, Timeline};

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
}
fn fresh(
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
        panic!("current reference expected")
    };
    page
}
fn enter(sequence: u64, document: &DocumentRef, clip: ct_model::ClipId) -> Request {
    let mut req = request(sequence);
    req.document = Some(document.clone());
    req.command = Command::FocusGroup { clip: U64(clip.0) };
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
fn group(timeline: Timeline) -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Group(Box::new(Group::new(timeline))),
        Time::ZERO,
        Some(Time::from_millis(2000)),
    )
}

#[test]
fn actual_mcp_focus_group_one_level_restore_retry_and_sticky_source_ownership() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let source = f.path("declared-group-navigation.bin");
    let bytes = b"Generated metadata-only source-choice fixture; no native decode, media accuracy or recognition claim.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let media = MediaId(903);
    let mut outer = None;
    let mut inner = None;
    let mut child_clip = None;
    let mut leaf_clip = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        project.media.push(MediaItem {
            id: media,
            path: source.clone(),
            name: "Declared scope source".into(),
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
        project.timeline.tracks[0].clips[0].source = ClipSource::Media {
            media,
            video_stream: None,
            audio_stream: Some(2),
        };
        project.timeline.tracks[0].clips[0].source_len = Some(Time::from_millis(2000));
        let mut child = Timeline::with_tracks(2);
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
        let mut leaf = Timeline::with_tracks(1);
        leaf_clip = Some(
            leaf.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([20, 40, 60, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap(),
        );
        inner = Some(child.insert_clip(1, group(leaf)).unwrap());
        outer = Some(project.timeline.insert_clip(1, group(child)).unwrap());
    });
    let outer = outer.unwrap();
    let inner = inner.unwrap();
    let child_clip = child_clip.unwrap();
    let leaf_clip = leaf_clip.unwrap();
    assert_eq!(
        outer, inner,
        "literal repeated local Group IDs demonstrate scope-local interpretation"
    );
    f.app.media.reset_for(f.app.doc.root_project());
    let root_time = Time::from_millis(1500) + Time(7);
    let root_range = Some((Time::from_millis(250), Time::from_millis(750)));
    let child_time = Time(111);
    let child_range = Some((Time(17), Time(51)));
    let leaf_time = Time(333);
    let leaf_range = Some((Time(63), Time(95)));
    f.app.set_selection(vec![root_clip]);
    f.app.state.playhead = root_time;
    f.app.state.timeline.range = root_range;
    // Ordinary UI pre-visits establish three local views. No model edit is used
    // to prepare view restoration; this command never copies a cached child Clip.
    crate::ui::groups::open(&mut f.app, outer);
    f.app.set_selection(vec![child_clip]);
    f.app.state.playhead = child_time;
    f.app.state.timeline.range = child_range;
    crate::ui::groups::open(&mut f.app, inner);
    f.app.set_selection(vec![leaf_clip]);
    f.app.state.playhead = leaf_time;
    f.app.state.timeline.range = leaf_range;
    crate::ui::groups::navigate(&mut f.app, Vec::new());
    assert_eq!(f.app.state.selection, vec![root_clip]);
    assert_eq!(f.app.state.playhead, root_time);
    assert_eq!(f.app.state.timeline.range, root_range);
    let held = crate::ui::audio_stream::Request::capture(&f.app)
        .expect("existing declared source-choice authority");
    let original = f.app.root_project().clone();
    let h = history(&f);
    let owner = f.app.doc.editor.owner();
    let instance = f.app.doc.instance_id();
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
            .contains(&json!("focus_group"))
    );
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["command"]["const"] == "focus_group")
        .unwrap();
    assert_eq!(rule["then"]["required"], json!(["command", "clip"]));
    assert_eq!(rule["then"]["additionalProperties"], false);
    let root = fresh(&mut f, &send, &replies, 1);
    assert!(root.document.focus.is_empty());
    for command in [
        json!({"command":"focus_group","clip":"02"}),
        json!({"command":"focus_group","clip":outer.0.to_string(),"path":[]}),
    ] {
        let mut malformed = call(101, &enter(2, &root.document, outer));
        malformed["params"]["arguments"]["command"] = command;
        send.send(lines(&[malformed])).unwrap();
        assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
        assert!(f.app.doc.editor.path().is_empty());
        assert_eq!(history(&f), h);
    }
    let first = enter(2, &root.document, outer);
    let changed = exchange(&mut f, &send, &replies, &first);
    let Outcome::GroupFocused { document, clip } = changed.result.as_ref().unwrap() else {
        panic!("one-level group entry expected")
    };
    let document = document.clone();
    assert_eq!(*clip, U64(outer.0));
    assert_eq!(document.focus, vec![U64(outer.0)]);
    assert_ne!(document, root.document);
    assert_eq!(f.app.doc.editor.path(), &[outer]);
    assert_eq!(f.app.state.selection, vec![child_clip]);
    assert_eq!(f.app.state.playhead, child_time);
    assert_eq!(f.app.state.timeline.range, child_range);
    assert!(!f.app.player.is_playing());
    assert!(f.app.state.preview_time.is_none());
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), h);
    f.app.player.play();
    assert_eq!(exchange(&mut f, &send, &replies, &first), changed);
    assert_eq!(f.app.doc.editor.path(), &[outer]);
    assert!(
        f.app.player.is_playing(),
        "retry does not re-enter or run pause hooks"
    );
    let stale = enter(3, &root.document, outer);
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let current = fresh(&mut f, &send, &replies, 4);
    let second = enter(5, &current.document, inner);
    let Outcome::GroupFocused { document, clip } =
        exchange(&mut f, &send, &replies, &second).result.unwrap()
    else {
        panic!("fresh local-ID entry expected")
    };
    assert_eq!(clip, U64(inner.0));
    assert_eq!(document.focus, vec![U64(outer.0), U64(inner.0)]);
    assert_eq!(f.app.doc.editor.path(), &[outer, inner]);
    assert_eq!(f.app.state.selection, vec![leaf_clip]);
    assert_eq!(f.app.state.playhead, leaf_time);
    assert_eq!(f.app.state.timeline.range, leaf_range);
    assert!(!f.app.player.is_playing());
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), h);
    let leaf = fresh(&mut f, &send, &replies, 6);
    let absent = enter(7, &leaf.document, outer);
    assert_eq!(
        exchange(&mut f, &send, &replies, &absent)
            .result
            .unwrap_err()
            .code,
        Code::NotFound,
        "no implicit climb/global fallback"
    );
    assert_eq!(f.app.doc.editor.path(), &[outer, inner]);
    crate::ui::groups::navigate(&mut f.app, Vec::new());
    assert_eq!(f.app.state.selection, vec![root_clip]);
    assert_eq!(f.app.state.playhead, root_time);
    assert_eq!(f.app.state.timeline.range, root_range);
    assert!(
        !held.execute(&mut f.app, 7),
        "A->B->A must not revive the held source action"
    );
    let stale = enter(8, &document, outer);
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let root = fresh(&mut f, &send, &replies, 9);
    let nongroup = enter(10, &root.document, root_clip);
    assert_eq!(
        exchange(&mut f, &send, &replies, &nongroup)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(f.app.doc.instance_id(), instance);
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    // Same authenticated route: enter one level, append an editable lane,
    // inspect its returned saved ID, Undo once, then ordinary return to root.
    let enter_again = enter(11, &root.document, outer);
    let Outcome::GroupFocused {
        document: child_document,
        ..
    } = exchange(&mut f, &send, &replies, &enter_again)
        .result
        .unwrap()
    else {
        panic!("fresh child view expected")
    };
    let old_track_count = f.app.project().timeline.tracks.len();
    let mut add = request(12);
    add.document = Some(child_document);
    add.command = Command::EditBatch {
        operations: vec![crate::automation::protocol::Edit::AddTrack {}],
    };
    let Outcome::Edited {
        document: edited_document,
        changed: true,
        operations,
    } = exchange(&mut f, &send, &replies, &add).result.unwrap()
    else {
        panic!("one ordinary track append expected")
    };
    let [crate::automation::protocol::EditResult::AddTrack { track }] = operations.as_slice()
    else {
        panic!("saved new track ID expected")
    };
    assert_eq!(f.app.project().timeline.tracks.len(), old_track_count + 1);
    assert_eq!(
        f.app.project().timeline.tracks.last().unwrap().id.0,
        track.0
    );
    let mut tracks = request(13);
    tracks.document = Some(edited_document.clone());
    tracks.command = Command::InspectTracks {
        offset: U64(0),
        limit: 64,
    };
    let Outcome::TracksInfo { inspection } =
        exchange(&mut f, &send, &replies, &tracks).result.unwrap()
    else {
        panic!("current child track page expected")
    };
    let new_row = inspection.tracks.last().unwrap();
    assert_eq!(new_row.id, *track);
    assert_eq!(new_row.clip_count, U64(0));
    let mut undo = request(14);
    undo.document = Some(edited_document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document: undone_document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one track-append Undo expected")
    };
    assert_eq!(f.app.project().timeline.tracks.len(), old_track_count);
    assert_eq!(f.app.root_project(), &original);
    assert!(f.app.doc.editor.can_redo());
    let mut back = request(15);
    back.document = Some(undone_document);
    back.command = Command::FocusRoot {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, &back).result,
        Ok(Outcome::FocusChanged { changed: true, .. })
    ));
    assert!(f.app.doc.editor.path().is_empty());
    assert_eq!(f.app.root_project(), &original);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
