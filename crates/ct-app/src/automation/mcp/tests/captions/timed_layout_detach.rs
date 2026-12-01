//! Authenticated explicit recovery; declared metadata only, with no source decode.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, Inspection};
use ct_model::{
    Clip, ClipId, ClipSource, Easing, Group, MediaId, MediaInfo, MediaItem, Project, Timeline,
    VideoStreamInfo,
    timed_layout::{CameraShape, Preset, Role, Segment},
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
fn pair(screen: ClipId, camera: ClipId) -> Edit {
    Edit::DetachTimedLayout {
        screen: U64(screen.0),
        camera: U64(camera.0),
    }
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn changed(reply: &Reply, screen: ClipId, camera: ClipId, expected: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("pair edit result")
    };
    assert_eq!(*changed, expected);
    assert_eq!(
        operations,
        &vec![EditResult::DetachTimedLayout {
            screen: U64(screen.0),
            camera: U64(camera.0)
        }]
    );
    document.clone()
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
    let before = f.app.root_project().clone();
    let h = history(f);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
        f.app.doc.editor.path().to_vec(),
    );
    assert_eq!(
        exchange(f, send, replies, req).result.unwrap_err().code,
        code
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(f), h);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range,
            f.app.doc.editor.path().to_vec()
        ),
        ui
    );
}
fn clip_mut(timeline: &mut Timeline, id: ClipId) -> &mut Clip {
    timeline
        .tracks
        .iter_mut()
        .flat_map(|track| &mut track.clips)
        .find(|clip| clip.id == id)
        .unwrap()
}
fn detached(project: &Project, screen: ClipId, camera: ClipId) -> Project {
    let mut expected = project.clone();
    for id in [screen, camera] {
        clip_mut(&mut expected.timeline, id).timed_layout = None;
    }
    expected
}
#[test]
fn actual_mcp_stale_pair_recovery_preserves_keys_partners_rollback_undo_retry_reopen_and_nested_locks()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let path = f.path("declared-timed-layout-source.bin");
    let source_bytes =
        b"Owned opaque metadata fixture, never decoded or source-qualified by detach.";
    std::fs::write(&path, source_bytes).unwrap();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let mut ids = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [320, 180];
        project.timeline = Timeline::with_tracks(4);
        project.media.push(MediaItem {
            id: MediaId(17),
            path: path.clone(),
            name: "Declared source without Ready/file authority".into(),
            cursor: None,
            info: MediaInfo {
                duration: Time::from_millis(4000),
                container: "declared".into(),
                video: vec![VideoStreamInfo {
                    index: 3,
                    width: 320,
                    height: 180,
                    frame_rate: None,
                    codec: "unverified".into(),
                    pixel_format: "unverified".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: None,
                }],
                audio: vec![],
                file_size: source_bytes.len() as u64,
                is_still_image: false,
            },
            provenance: None,
        });
        let incoming = || {
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Media {
                    media: MediaId(17),
                    video_stream: Some(3),
                    audio_stream: None,
                },
                Time::from_millis(100),
                Some(Time::from_millis(4000)),
            )
        };
        let screen = project.timeline.insert_clip(0, incoming()).unwrap();
        let camera = project.timeline.insert_clip(1, incoming()).unwrap();
        let mut request = crate::timed_layout::new_request(project, screen, camera).unwrap();
        request.sequence.options.camera_shape = CameraShape::Circle;
        request.sequence.segments.push(Segment {
            start: Time::from_millis(1000),
            preset: Preset::SideBySide,
            transition: Time::from_millis(200),
            easing: Easing::Linear,
        });
        crate::timed_layout::apply(project, &request).unwrap();
        clip_mut(&mut project.timeline, screen)
            .audio
            .volume
            .set_at(Time(41), 0.5, true);
        clip_mut(&mut project.timeline, camera).audio.keep_pitch = false;
        let mut child = Timeline::with_tracks(2);
        let mut child_screen_clip = project.timeline.clip(screen).unwrap().clone();
        child_screen_clip.id = ClipId(0);
        let mut child_camera_clip = project.timeline.clip(camera).unwrap().clone();
        child_camera_clip.id = ClipId(0);
        let child_screen = child.insert_clip(0, child_screen_clip).unwrap();
        let child_camera = child.insert_clip(1, child_camera_clip).unwrap();
        child.captions.add(
            Time::from_millis(100),
            Time::from_millis(200),
            "Child manual caption".into(),
        );
        let partner = project
            .timeline
            .insert_clip(2, project.timeline.clip(screen).unwrap().clone())
            .unwrap();
        project
            .timeline
            .link_clips(&[screen, camera, partner])
            .unwrap();
        project.timeline.tracks[2].locked = true;
        let group = project
            .timeline
            .insert_clip(
                3,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )
            .unwrap();
        project.timeline.tracks[3].hidden = true;
        project.timeline.captions.add(
            Time::from_millis(200),
            Time::from_millis(300),
            "Root manual caption".into(),
        );
        project.timeline.add_marker(Time(17), "Root manual marker");
        project.timeline.validate().unwrap();
        // Malformed saved recipe shape and swapped old role are recovery inputs.
        clip_mut(&mut project.timeline, screen)
            .timed_layout
            .as_mut()
            .unwrap()
            .sequence
            .duration = Time(-1);
        clip_mut(&mut project.timeline, camera)
            .timed_layout
            .as_mut()
            .unwrap()
            .role = Role::Screen;
        clip_mut(&mut project.timeline, camera)
            .transform
            .position
            .set_at(Time(53), [7.0, -3.0], true);
        ids = Some((screen, camera, partner, group, child_screen, child_camera));
    });
    let (screen, camera, partner, group, child_screen, child_camera) = ids.unwrap();
    f.app.set_selection(vec![screen, camera, partner]);
    f.app.state.playhead = Time(333);
    f.app.state.timeline.range = Some((Time(19), Time::from_millis(1700)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    let expected = detached(&original, screen, camera);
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
    let missing = next(&mut sequence, None, batch(vec![pair(screen, camera)]));
    refuse(&mut f, &send, &replies, &missing, Code::StaleDocument);
    let rollback = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![
            pair(screen, camera),
            Edit::RenameClip {
                clip: U64(99999),
                name: Some("missing".into()),
            },
        ]),
    );
    refuse(&mut f, &send, &replies, &rollback, Code::NotFound);
    assert_eq!(f.app.root_project(), &original);
    // Existing position authoring refuses recipe ownership. One ordered batch
    // can explicitly relinquish it, then edit a key; the reverse order refuses.
    let key_time = Time::from_millis(250);
    let position = Edit::UpsertClipPositionKey {
        clip: U64(screen.0),
        time: crate::automation::protocol::I64(key_time.ticks()),
        x_millipixels: crate::automation::protocol::I64(11_000),
        y_millipixels: crate::automation::protocol::I64(-7_000),
    };
    let reverse = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![position.clone(), pair(screen, camera)]),
    );
    refuse(&mut f, &send, &replies, &reverse, Code::InvalidEdit);
    let ordered = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(screen, camera), position]),
    );
    let response = exchange(&mut f, &send, &replies, &ordered);
    let Outcome::Edited {
        document: ordered_document,
        changed: true,
        operations,
    } = response.result.unwrap()
    else {
        panic!("ordered detach/key transaction");
    };
    assert_eq!(
        operations,
        vec![
            EditResult::DetachTimedLayout {
                screen: U64(screen.0),
                camera: U64(camera.0)
            },
            EditResult::UpsertClipPositionKey {
                clip: U64(screen.0)
            }
        ]
    );
    let mut ordered_expected = expected.clone();
    clip_mut(&mut ordered_expected.timeline, screen)
        .transform
        .position
        .set_at(key_time, [11.0, -7.0], true);
    assert_eq!(f.app.root_project(), &ordered_expected);
    let undo = next(&mut sequence, Some(&ordered_document), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result.unwrap(),
        Outcome::History { changed: true, .. }
    ));
    assert_eq!(f.app.root_project(), &original);
    assert!(
        !f.app.doc.editor.can_undo(),
        "one Undo restores both recipes and the key"
    );
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let locked = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(screen, camera)]),
    );
    refuse(&mut f, &send, &replies, &locked, Code::Locked);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].locked = false);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let detach = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(screen, camera)]),
    );
    let receipt = exchange(&mut f, &send, &replies, &detach);
    let document = changed(&receipt, screen, camera, true);
    assert_eq!(f.app.root_project(), &expected);
    assert!(
        f.app
            .root_project()
            .timeline
            .clip(partner)
            .unwrap()
            .timed_layout
            .is_some()
    );
    assert_eq!(exchange(&mut f, &send, &replies, &detach), receipt);
    let h = history(&f);
    let noop = next(
        &mut sequence,
        Some(&document),
        batch(vec![pair(screen, camera)]),
    );
    changed(
        &exchange(&mut f, &send, &replies, &noop),
        screen,
        camera,
        false,
    );
    assert_eq!(history(&f), h);
    // Unrelated stored recipe floats must not affect the presence-only no-op gate.
    f.app.doc.editor.apply_root_untracked(|project| {
        clip_mut(&mut project.timeline, partner)
            .timed_layout
            .as_mut()
            .unwrap()
            .sequence
            .options
            .padding = f32::from_bits(0x7fc01234);
        clip_mut(&mut project.timeline, screen).audio.volume.value = f32::NAN;
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let noop = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(screen, camera)]),
    );
    changed(
        &exchange(&mut f, &send, &replies, &noop),
        screen,
        camera,
        false,
    );
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(
        f.app
            .root_project()
            .timeline
            .clip(partner)
            .unwrap()
            .timed_layout
            .as_ref()
            .unwrap()
            .sequence
            .options
            .padding
            .to_bits(),
        0x7fc01234
    );
    f.app.doc.editor.apply_root_untracked(|project| {
        clip_mut(&mut project.timeline, partner)
            .timed_layout
            .as_mut()
            .unwrap()
            .sequence
            .options
            .padding = 0.025;
        clip_mut(&mut project.timeline, screen).audio.volume.value = 1.0;
    });
    assert_eq!(f.app.root_project(), &expected);
    let id = f.app.doc.editor.undo_id();
    assert!(id.is_some());
    f.app.reopen_live_edit(id, "Human timed-layout typing");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let noop = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(screen, camera)]),
    );
    refuse(&mut f, &send, &replies, &noop, Code::Busy);
    assert!(f.app.has_open_live_edit());
    f.app.finish_live_edit();
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let noop = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(screen, camera)]),
    );
    refuse(&mut f, &send, &replies, &noop, Code::Busy);
    f.app.state.pending = None;
    let draft = crate::project_format::FormatDraft::from_project(f.app.root_project());
    f.app.state.project_format.draft = Some(draft);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let noop = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(screen, camera)]),
    );
    refuse(&mut f, &send, &replies, &noop, Code::Busy);
    assert_eq!(f.app.state.project_format.draft, Some(draft));
    f.app.state.project_format.draft = None;
    let stale = next(
        &mut sequence,
        Some(&document),
        batch(vec![pair(screen, camera)]),
    );
    refuse(&mut f, &send, &replies, &stale, Code::StaleDocument);
    let saved = f.path("detached-layout.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let undo = next(&mut sequence, Some(&read.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one pair Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &detach), receipt);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert!(f.app.doc.editor.focus(vec![group]));
    f.app.set_selection(vec![child_screen, child_camera]);
    let root_before = f.app.root_project().clone();
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[3].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let nested = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(child_screen, child_camera)]),
    );
    refuse(&mut f, &send, &replies, &nested, Code::Locked);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[3].locked = false);
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[1].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let nested = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(child_screen, child_camera)]),
    );
    refuse(&mut f, &send, &replies, &nested, Code::Locked);
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[1].locked = false);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let no_global_fallback = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(screen, camera)]),
    );
    refuse(&mut f, &send, &replies, &no_global_fallback, Code::NotFound);
    let nested = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(child_screen, child_camera)]),
    );
    let nested_receipt = exchange(&mut f, &send, &replies, &nested);
    changed(&nested_receipt, child_screen, child_camera, true);
    let mut nested_expected = root_before.clone();
    let ClipSource::Group(child) = &mut clip_mut(&mut nested_expected.timeline, group).source
    else {
        unreachable!()
    };
    for id in [child_screen, child_camera] {
        clip_mut(&mut child.timeline, id).timed_layout = None;
    }
    assert_eq!(
        f.app.root_project(),
        &nested_expected,
        "only local recipe slots; no wrapper refresh or root partner write"
    );
    f.app.doc.editor.apply_root_untracked(|project| {
        clip_mut(&mut project.timeline, group).source_len = Some(Time::from_millis(1999))
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let nested_noop = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![pair(child_screen, child_camera)]),
    );
    refuse(&mut f, &send, &replies, &nested_noop, Code::InvalidEdit);
    f.app.doc.editor.apply_root_untracked(|project| {
        clip_mut(&mut project.timeline, group).source_len = Some(Time::from_millis(2000))
    });
    assert_eq!(f.app.root_project(), &nested_expected);
    let saved = f.path("nested-detached-layout.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &nested_expected
    );
    assert!(f.app.doc.editor.focus(vec![]));
    f.app.set_selection(vec![screen, camera, partner]);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    assert_eq!(std::fs::read(&path).unwrap(), source_bytes);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
