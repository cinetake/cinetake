//! Explicit host HTML grant -> actual MCP worker -> existing offline training ZIP.
use super::*;
use crate::automation::protocol::{DocumentRef, ExportGrantProfile, Inspection};
use ct_model::{
    FrameRate,
    training::{Hotspot, Question},
};
use std::{
    collections::BTreeMap,
    fs,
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
        panic!("fresh HTML export reference expected")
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
        panic!("current host grant expected")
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

fn contents(path: &Path) -> BTreeMap<String, Vec<u8>> {
    assert!(fs::metadata(path).unwrap().len() < 8 * 1024 * 1024);
    let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    assert_eq!(archive.len(), 6);
    let mut files = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        assert!(
            [
                "index.html",
                "player.js",
                "player.css",
                "training.js",
                "training.css",
                "video.mp4"
            ]
            .contains(&name.as_str())
        );
        assert_eq!(entry.compression(), zip::CompressionMethod::Stored);
        assert!(entry.size() < 4 * 1024 * 1024);
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        assert!(!bytes.is_empty());
        assert!(files.insert(name, bytes).is_none());
    }
    files
}

fn player(files: &BTreeMap<String, Vec<u8>>) {
    let html = std::str::from_utf8(&files["index.html"]).unwrap();
    assert!(html.contains("src=\"video.mp4\""));
    assert!(html.contains("data-pass-percent=\"75\""));
    assert!(html.contains(
        "<article data-question-id=\"1\" data-question-time=\"0.4\" data-correct=\"1\">"
    ));
    assert!(html.contains("Literal &lt;quiz&gt; &amp; &quot;question&quot;"));
    assert!(html.contains("<li>Wrong</li><li>Right &amp; safe</li>"));
    assert!(html.contains("data-hotspot-id=\"2\" data-hotspot-start=\"0.1\" data-hotspot-end=\"0.8\" data-hotspot-target=\"0.9\" data-x=\"0.25\" data-y=\"0.25\" data-width=\"0.5\" data-height=\"0.5\""));
    assert!(html.contains("Jump &lt;literal&gt;"));
    assert!(html.contains("data-start=\"0.25\""));
    assert!(html.contains("Marker &lt;one&gt;"));
    assert!(html.contains("<template id=\"caption-cues\"><span data-caption-start=\"0.1\" data-caption-end=\"0.7\">Caption &lt;literal&gt; &amp; &quot;quote&quot;</span></template>"));
    // Existing Soft delivery embeds cue data; player.js creates native WebVTT
    // cues at runtime. No standalone .vtt entry/new renderer is invented here.
    let script = std::str::from_utf8(&files["player.js"]).unwrap();
    assert!(script.contains("new VTTCue(start, end, literal(node.textContent))"));
    assert!(script.contains("video.addTextTrack(\"captions\""));
    assert!(script.contains(
        "text.replaceAll(\"&\", \"&amp;\").replaceAll(\"<\", \"&lt;\").replaceAll(\">\", \"&gt;\")"
    ));
    assert!(!html.contains("scorm12.js") && !html.contains("imsmanifest.xml"));
}

#[test]
fn actual_mcp_explicit_html_grant_export_zip_training_captions_retry_and_no_clobber() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app
        .edit("Accepted generated offline lesson", |project| {
            project.settings.canvas = [32, 32];
            project.settings.frame_rate = FrameRate::new(10, 1);
            project.timeline.tracks[0].clips[0].duration = Time::from_millis(1000);
            project
                .timeline
                .add_marker(Time::from_millis(250), "Marker <one>");
            project.timeline.captions.add(
                Time::from_millis(100),
                Time::from_millis(700),
                "Caption <literal> & \"quote\"".into(),
            );
            project.training.pass_percent = 75;
            project.training.questions.push(Question {
                id: 1,
                time: Time::from_millis(400),
                prompt: "Literal <quiz> & \"question\"".into(),
                choices: vec!["Wrong".into(), "Right & safe".into()],
                correct: 1,
                correct_feedback: "Correct <literal>".into(),
                incorrect_feedback: "Again".into(),
                kind: ct_model::training::QuestionKind::SingleChoice,
                correct_choices: Vec::new(),
                weight: 1,
            });
            project.training.hotspots.push(Hotspot {
                id: 2,
                label: "Jump <literal>".into(),
                start: Time::from_millis(100),
                end: Time::from_millis(800),
                target: Time::from_millis(900),
                rect: [0.25, 0.25, 0.5, 0.5],
            });
            project
                .training
                .validate_for_duration(Time::from_millis(1000))
                .unwrap();
            Ok(())
        })
        .unwrap();
    let source = f.path("accepted-offline-lesson.ctproj");
    f.app.doc.save_as_new(&source).unwrap();
    let source_bytes = fs::read(&source).unwrap();
    let modified = fs::metadata(&source).unwrap().modified().unwrap();
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let owner = f.app.doc.editor.owner();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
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
    let unused_mp4 = f.path("unused-software.mp4");
    crate::automation::grant_export(&mut f.app, unused_mp4.clone());
    let (old, profile) = grant(&mut f, &send, &replies, &mut sequence);
    let old = old.unwrap();
    assert_eq!(profile, Some(ExportGrantProfile::SoftwareMp4));
    let destination = f.path("approved-offline.zip");
    crate::automation::grant_html_export(&mut f.app, destination.clone());
    assert!(f.app.automation.view().error.is_none());
    assert_eq!(
        f.app.automation.view().export_profile,
        Some(ExportGrantProfile::OfflineHtml)
    );
    let (current, profile) = grant(&mut f, &send, &replies, &mut sequence);
    let current = current.unwrap();
    assert_ne!(old, current);
    assert_eq!(profile, Some(ExportGrantProfile::OfflineHtml));
    let old_req = next(
        &mut sequence,
        Some(&initial.document),
        Command::ExportStart { grant: old },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &old_req)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert!(!unused_mp4.exists());
    let mut probe = request(sequence);
    probe.document = Some(initial.document.clone());
    probe.command = Command::ExportStart { grant: current };
    let mut wire = call(101, &probe);
    wire["params"]["arguments"]["command"]["format"] = json!("html");
    send.send(lines(&[wire])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    let start = next(
        &mut sequence,
        Some(&initial.document),
        Command::ExportStart { grant: current },
    );
    let started = exchange(&mut f, &send, &replies, &start);
    let Outcome::Job { job, .. } = started.result.as_ref().unwrap() else {
        panic!("shared owned HTML export job expected")
    };
    let job = *job;
    assert_eq!(
        exchange(&mut f, &send, &replies, &start),
        started,
        "exact retry cannot launch a second export"
    );
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "tiny generated HTML worker must retire"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let status = next(
        &mut sequence,
        Some(&initial.document),
        Command::JobStatus { job },
    );
    let terminal = exchange(&mut f, &send, &replies, &status);
    assert!(
        matches!(terminal.result, Ok(Outcome::Job { state, error: None, .. }) if state == "completed")
    );
    assert!(
        !f.app.automation.is_busy(),
        "completion follows actual worker retirement"
    );
    assert_eq!(grant(&mut f, &send, &replies, &mut sequence), (None, None));
    let files = contents(&destination);
    player(&files);
    let video = f.path("observed-html-video.mp4");
    fs::write(&video, &files["video.mp4"]).unwrap();
    let info = ct_media::probe(&video).unwrap();
    assert_eq!(info.video.len(), 1);
    assert_eq!((info.video[0].width, info.video[0].height), (32, 32));
    assert_eq!(info.video[0].codec, "h264");
    assert_eq!(info.video[0].frame_rate, Some(FrameRate::new(10, 1)));
    assert_eq!(info.audio.len(), 1);
    assert_eq!(info.audio[0].codec, "aac");
    let mut decoder = ct_media::VideoDecoder::open(&video, None).unwrap();
    let mut frames = 0;
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!((frame.width, frame.height), (32, 32));
        assert_eq!(frame.pts, Time::from_millis(frames * 100));
        frames += 1;
        assert!(frames <= 10);
    }
    assert_eq!(frames, 10);
    assert!(decoder.next_frame().unwrap().is_none());
    drop(decoder);
    let zip_bytes = fs::read(&destination).unwrap();
    assert_eq!(exchange(&mut f, &send, &replies, &start), started);
    assert_eq!(fs::read(&destination).unwrap(), zip_bytes);
    let occupied = f.path("occupied-after-grant.zip");
    crate::automation::grant_html_export(&mut f.app, occupied.clone());
    let (late, profile) = grant(&mut f, &send, &replies, &mut sequence);
    assert_eq!(profile, Some(ExportGrantProfile::OfflineHtml));
    let sentinel = b"late generated destination occupant";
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
    assert_eq!(fs::read(&destination).unwrap(), zip_bytes);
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
