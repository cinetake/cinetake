//! Actual authenticated MCP export of the current paused root frame to a host grant.
use super::*;
use crate::automation::protocol::{DocumentRef, ExportGrantProfile, Inspection};
use ct_model::{Clip, ClipSource};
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

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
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
        panic!("fresh frame export reference expected")
    };
    page
}

fn grant(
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
        panic!("current host frame grant expected")
    };
    (export, export_profile)
}

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}

#[test]
fn actual_mcp_frame_png_host_grant_paused_pixels_retry_and_no_clobber() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app
        .edit("Generated paused frame fixture", |project| {
            project.settings.canvas = [32, 32];
            let first = &mut project.timeline.tracks[0].clips[0];
            first.source = ClipSource::Color([255, 0, 0, 255]);
            first.duration = Time::from_millis(500);
            project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::from_millis(500),
                    Time::from_millis(1500),
                    ClipSource::Color([0, 0, 255, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            Ok(())
        })
        .unwrap();
    let source = f.path("accepted-frame-project.ctproj");
    f.app.doc.save_as_new(&source).unwrap();
    let source_bytes = fs::read(&source).unwrap();
    let modified = fs::metadata(&source).unwrap().modified().unwrap();
    // The selected red clip and red-only range must not choose the exported frame.
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(750) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(400)));
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let owner = f.app.doc.editor.owner();
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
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
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(grant(&mut f, &send, &replies, &mut sequence), (None, None));
    let destination = f.path("approved-paused-frame.png");
    assert!(!destination.exists());
    crate::automation::grant_frame_png(&mut f.app, destination.clone());
    assert!(f.app.automation.view().error.is_none());
    assert_eq!(
        f.app.automation.view().export_profile,
        Some(ExportGrantProfile::FramePng)
    );
    let (current, profile) = grant(&mut f, &send, &replies, &mut sequence);
    let current = current.unwrap();
    assert_eq!(profile, Some(ExportGrantProfile::FramePng));
    // Client options cannot replace the host-selected current frame or destination.
    let mut probe = request(sequence);
    probe.document = Some(initial.document.clone());
    probe.command = Command::ExportStart { grant: current };
    let mut wire = call(101, &probe);
    wire["params"]["arguments"]["command"]["time"] = json!("0");
    send.send(lines(&[wire])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    assert_eq!(
        grant(&mut f, &send, &replies, &mut sequence),
        (Some(current), Some(ExportGrantProfile::FramePng))
    );
    let start = next(
        &mut sequence,
        Some(&initial.document),
        Command::ExportStart { grant: current },
    );
    let started = exchange(&mut f, &send, &replies, &start);
    let Outcome::Job {
        job,
        completed_frames,
        total_frames,
        ..
    } = started.result.as_ref().unwrap()
    else {
        panic!("owned single PNG export job expected")
    };
    let job = *job;
    assert_eq!(*total_frames, Some(U64(1)));
    assert!(matches!(completed_frames, Some(U64(0 | 1))));
    assert_eq!(
        exchange(&mut f, &send, &replies, &start),
        started,
        "exact retry cannot launch another frame writer"
    );
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "tiny generated PNG worker must retire"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let status = next(
        &mut sequence,
        Some(&initial.document),
        Command::JobStatus { job },
    );
    let terminal = exchange(&mut f, &send, &replies, &status);
    assert!(matches!(
        terminal.result,
        Ok(Outcome::Job {
            state,
            error: None,
            completed_frames: Some(U64(1)),
            total_frames: Some(U64(1)),
            ..
        }) if state == "completed"
    ));
    assert!(!f.app.automation.is_busy());
    assert_eq!(grant(&mut f, &send, &replies, &mut sequence), (None, None));
    let pixels = image::open(&destination).unwrap().into_rgba8();
    assert_eq!(pixels.dimensions(), (32, 32));
    assert!(pixels.pixels().all(|pixel| pixel.0 == [0, 0, 255, 255]));
    let png_bytes = fs::read(&destination).unwrap();
    assert_eq!(exchange(&mut f, &send, &replies, &start), started);
    assert_eq!(fs::read(&destination).unwrap(), png_bytes);
    let occupied = f.path("occupied-after-png-grant.png");
    crate::automation::grant_frame_png(&mut f.app, occupied.clone());
    let (late, profile) = grant(&mut f, &send, &replies, &mut sequence);
    assert_eq!(profile, Some(ExportGrantProfile::FramePng));
    let sentinel = b"generated late PNG destination occupant";
    fs::write(&occupied, sentinel).unwrap();
    let req = next(
        &mut sequence,
        Some(&initial.document),
        Command::ExportStart {
            grant: late.unwrap(),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert_eq!(fs::read(&occupied).unwrap(), sentinel);
    assert_eq!(fs::read(&destination).unwrap(), png_bytes);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(history(&f), before_history);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    assert_eq!(fs::metadata(&source).unwrap().modified().unwrap(), modified);
    assert!(!f.app.automation.is_busy());
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
