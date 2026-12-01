//! Actual authenticated host-approved whole-root GIF export of generated Color animation.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, ExportGrantProfile};
use ct_model::{Clip, ClipId, ClipSource, FrameRate, Group, Timeline};
use std::{
    fs,
    time::{Duration, Instant},
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn grants(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> (Option<U64>, Option<ExportGrantProfile>) {
    let req = next(sequence, None, Command::Grants {});
    let Outcome::Grants {
        export,
        export_profile,
        ..
    } = exchange(f, send, replies, &req).result.unwrap()
    else {
        panic!("host GIF grant")
    };
    (export, export_profile)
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
fn native(path: &std::path::Path) {
    let bytes = fs::read(path).unwrap();
    assert!(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"));
    let info = ct_media::probe(path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    assert_eq!([info.video[0].width, info.video[0].height], [32, 24]);
    assert_eq!(info.video[0].codec, "gif");
    assert!(
        info.duration >= Time::from_millis(900) && info.duration <= Time::from_millis(1200),
        "ordinary one-second GIF duration: {:?}",
        info.duration
    );
    let mut decoder = ct_media::VideoDecoder::open(path, Some(info.video[0].index)).unwrap();
    for (millis, expected) in [(100, [255, 0, 0, 255]), (700, [0, 0, 255, 255])] {
        let frame = decoder
            .frame_at(Time::from_millis(millis))
            .unwrap()
            .unwrap();
        assert_eq!([frame.width, frame.height], [32, 24]);
        assert!(frame.pts >= Time::ZERO && frame.pts <= Time::from_millis(millis));
        let (pixels, remainder) = frame.rgba.as_chunks::<4>();
        assert!(remainder.is_empty());
        assert_eq!(pixels.len(), 32 * 24);
        for pixel in pixels {
            assert!(
                pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
                "native GIF at{millis}: {pixel:?}"
            );
        }
    }
}

#[test]
fn animated_gif_actual_mcp_exact_host_grant_whole_root_native_animation_retry_status_and_no_clobber()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let mut group = None;
    let child = ClipId(701);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.settings.canvas = [32, 24];
        project.settings.frame_rate = FrameRate::new(10, 1);
        let first = &mut project.timeline.tracks[0].clips[0];
        first.duration = Time::from_millis(500);
        first.source = ClipSource::Color([255, 0, 0, 255]);
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_millis(500),
                    Time::from_millis(500),
                    ClipSource::Color([0, 0, 255, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let mut nested = Timeline::with_tracks(1);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(500),
            ClipSource::Color([0, 255, 0, 255]),
            Time::ZERO,
            None,
        );
        clip.id = child;
        nested.insert_clip(0, clip).unwrap();
        project.timeline.add_track(1);
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(500),
                        ClipSource::Group(Box::new(Group::new(nested))),
                        Time::ZERO,
                        Some(Time::from_millis(500)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[1].hidden = true;
        project
            .timeline
            .add_marker(Time(17), "No GIF chapter stream");
    });
    let parent = fs::canonicalize(f.path("saved.ctproj").parent().unwrap()).unwrap();
    let source = parent.join("accepted-animation.ctproj");
    f.app.doc.save_as_new(&source).unwrap();
    let source_bytes = fs::read(&source).unwrap();
    let modified = fs::metadata(&source).unwrap().modified().unwrap();
    assert!(f.app.doc.editor.focus(vec![group.unwrap()]));
    f.app.set_selection(vec![child]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.player.seek(f.app.state.playhead);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(100)));
    let before = f.app.root_project().clone();
    let h = history(&f);
    let owner = f.app.doc.editor.owner();
    let ui = (
        f.app.doc.editor.path().to_vec(),
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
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
    let current = fresh(&mut f, &send, &replies, sequence).document;
    sequence += 1;
    assert_eq!(grants(&mut f, &send, &replies, &mut sequence), (None, None));
    let destination = parent.join("host-approved.gif");
    crate::automation::grant_animated_gif(&mut f.app, destination.clone());
    assert!(f.app.automation.view().error.is_none());
    assert_eq!(
        f.app.automation.view().export_profile,
        Some(ExportGrantProfile::AnimatedGif)
    );
    let (grant, profile) = grants(&mut f, &send, &replies, &mut sequence);
    let grant = grant.unwrap();
    assert_eq!(profile, Some(ExportGrantProfile::AnimatedGif));
    assert!(!destination.exists());
    // Invalid MCP extras never reach service or consume this prepared sequence.
    let start = next(
        &mut sequence,
        Some(&current),
        Command::ExportStart { grant },
    );
    for field in [
        "path", "profile", "options", "frame", "time", "range", "codec",
    ] {
        let mut wire = call(101, &start);
        wire["params"]["arguments"]["command"][field] = json!("client may not choose");
        send.send(lines(&[wire])).unwrap();
        assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
        assert!(!destination.exists());
    }
    let started = exchange(&mut f, &send, &replies, &start);
    let Outcome::Job { job, .. } = started.result.as_ref().unwrap() else {
        panic!("shared owned GIF job")
    };
    let job = *job;
    assert_eq!(grants(&mut f, &send, &replies, &mut sequence), (None, None));
    assert_eq!(exchange(&mut f, &send, &replies, &start), started);
    let status = next(&mut sequence, Some(&current), Command::JobStatus { job });
    assert!(
        matches!(exchange(&mut f,&send,&replies,&status).result,Ok(Outcome::Job{state,error:None,..})if state=="running"||state=="completed")
    );
    let until = Instant::now() + Duration::from_secs(30);
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(Instant::now() < until, "GIF worker did not retire");
        thread::sleep(Duration::from_millis(5));
    }
    let status = next(&mut sequence, Some(&current), Command::JobStatus { job });
    assert!(
        matches!(exchange(&mut f,&send,&replies,&status).result,Ok(Outcome::Job{state,error:None,completed_frames:Some(U64(10)),total_frames:Some(U64(10)),..})if state=="completed")
    );
    assert!(!f.app.automation.is_busy());
    native(&destination);
    let gif_bytes = fs::read(&destination).unwrap();
    assert_eq!(exchange(&mut f, &send, &replies, &start), started);
    assert_eq!(fs::read(&destination).unwrap(), gif_bytes);
    let cancel = next(&mut sequence, Some(&current), Command::JobCancel { job });
    let terminal = exchange(&mut f, &send, &replies, &cancel);
    assert!(matches!(&terminal.result,Ok(Outcome::Job{state,..})if state=="completed"));
    assert_eq!(exchange(&mut f, &send, &replies, &cancel), terminal);
    assert_eq!(fs::read(&destination).unwrap(), gif_bytes);
    crate::automation::grant_animated_gif(&mut f.app, destination.clone());
    assert!(f.app.automation.view().error.is_some());
    assert_eq!(fs::read(&destination).unwrap(), gif_bytes);
    let late = parent.join("late-occupant.gif");
    crate::automation::grant_animated_gif(&mut f.app, late.clone());
    let (late_grant, profile) = grants(&mut f, &send, &replies, &mut sequence);
    assert_eq!(profile, Some(ExportGrantProfile::AnimatedGif));
    let sentinel = b"new destination occupant must survive";
    fs::write(&late, sentinel).unwrap();
    let collision = next(
        &mut sequence,
        Some(&current),
        Command::ExportStart {
            grant: late_grant.unwrap(),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &collision)
            .result
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert_eq!(fs::read(&late).unwrap(), sentinel);
    assert_eq!(
        grants(&mut f, &send, &replies, &mut sequence),
        (late_grant, Some(ExportGrantProfile::AnimatedGif))
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(
        (
            f.app.doc.editor.path().to_vec(),
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    assert_eq!(fs::metadata(&source).unwrap().modified().unwrap(), modified);
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 3);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
