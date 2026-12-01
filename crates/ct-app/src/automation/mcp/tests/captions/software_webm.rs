//! Actual Client/MCP WebM with criteria fixed before execution, native lossy clocks intact.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, ExportGrantProfile};
use ct_model::{Clip, ClipId, ClipSource, FrameRate, Group, MediaId, MediaItem, Timeline};
use std::{
    f64::consts::TAU,
    fs,
    time::{Duration, Instant},
};
const RATE: u32 = 48000;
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
        panic!("host WebM grant")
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
fn source(path: &std::path::Path) {
    let size = RATE * 8;
    let mut bytes = Vec::with_capacity(44 + size as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + size).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&3_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 8).to_le_bytes());
    bytes.extend_from_slice(&8_u16.to_le_bytes());
    bytes.extend_from_slice(&32_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&size.to_le_bytes());
    for index in 0..RATE {
        let t = f64::from(index) / f64::from(RATE);
        for (amplitude, frequency) in [(0.2, 440.0), (0.1, 880.0)] {
            bytes.extend_from_slice(
                &((amplitude * (TAU * frequency * t).sin()) as f32).to_le_bytes(),
            );
        }
    }
    fs::write(path, bytes).unwrap();
}
fn native(path: &std::path::Path) {
    let bytes = fs::read(path).unwrap();
    assert!(bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]));
    // The shared demuxer name also reports Matroska. Verify this generated
    // file's actual WebM DocType rather than treating that name as a witness.
    let doc_type = b"\x42\x82\x84webm";
    assert!(
        bytes[..bytes.len().min(256)]
            .windows(doc_type.len())
            .any(|element| element == doc_type),
        "generated EBML DocType must be webm"
    );
    let info = ct_media::probe(path).unwrap();
    assert!(info.container.split(',').any(|value| value == "webm"));
    assert_eq!(info.video.len(), 1);
    assert_eq!(info.video[0].codec, "vp9");
    assert_eq!([info.video[0].width, info.video[0].height], [32, 24]);
    assert_eq!(info.audio.len(), 1);
    assert_eq!(info.audio[0].codec, "opus");
    assert_eq!(
        (info.audio[0].sample_rate, info.audio[0].channels),
        (RATE, 2)
    );
    assert!(
        info.duration >= Time::from_millis(900) && info.duration <= Time::from_millis(1300),
        "ordinary lossy container duration: {:?}",
        info.duration
    );
    let mut decoder = ct_media::VideoDecoder::open(path, Some(info.video[0].index)).unwrap();
    let mut count = 0;
    let mut previous: Option<Time> = None;
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert!(count < 10);
        if let Some(previous) = previous {
            let delta = frame
                .pts
                .ticks()
                .checked_sub(previous.ticks())
                .expect("reported clock fits");
            assert!(
                delta.abs_diff(Time::from_millis(100).ticks())
                    <= Time::from_millis(1).ticks() as u64,
                "adjacent reported WebM PTS: {:?} -> {:?}",
                previous,
                frame.pts
            );
        }
        previous = Some(frame.pts);
        assert_eq!([frame.width, frame.height], [32, 24]);
        let expected = if count < 5 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        };
        let (pixels, remainder) = frame.rgba.as_chunks::<4>();
        assert!(remainder.is_empty());
        assert_eq!(pixels.len(), 32 * 24);
        for pixel in pixels {
            assert!(
                pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 12),
                "lossy WebM frame{count}: {pixel:?}"
            );
        }
        count += 1;
    }
    assert_eq!(count, 10);
    drop(decoder);
    // Use decoder-reported stream-relative PTS directly. No guessed container
    // start offset, universal PTS-zero or exact decoded-count claim is introduced.
    let mut decoder =
        ct_media::AudioDecoder::open(path, Some(info.audio[0].index), RATE, 2).unwrap();
    let mut n = 0_u64;
    let mut energy = [0.0_f64; 2];
    let mut sine = [[0.0_f64; 2]; 2];
    let mut cosine = [[0.0_f64; 2]; 2];
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        let (frames, remainder) = chunk.samples.as_chunks::<2>();
        assert!(remainder.is_empty());
        assert!(chunk.samples.iter().all(|sample| sample.is_finite()));
        for (index, frame) in frames.iter().enumerate() {
            let t = chunk.pts.as_seconds() + index as f64 / f64::from(RATE);
            if !(0.2..0.8).contains(&t) {
                continue;
            }
            n += 1;
            for (channel, sample) in frame.iter().enumerate() {
                let sample = f64::from(*sample);
                energy[channel] += sample * sample;
                for (tone, frequency) in [440.0, 880.0].into_iter().enumerate() {
                    sine[channel][tone] += sample * (TAU * frequency * t).sin();
                    cosine[channel][tone] += sample * (TAU * frequency * t).cos();
                }
            }
        }
    }
    assert!(
        n >= u64::from(RATE / 2),
        "middle presented audio coverage {n}"
    );
    let rms = energy.map(|sum| (sum / n as f64).sqrt());
    assert!((0.10..0.18).contains(&rms[0]), "left lossy RMS {}", rms[0]);
    assert!(
        (0.045..0.095).contains(&rms[1]),
        "right lossy RMS {}",
        rms[1]
    );
    let amplitude = |channel: usize, tone: usize| {
        2.0 * sine[channel][tone].hypot(cosine[channel][tone]) / n as f64
    };
    assert!(
        (0.16..0.24).contains(&amplitude(0, 0)),
        "left440 amplitude {}",
        amplitude(0, 0)
    );
    assert!(
        (0.075..0.125).contains(&amplitude(1, 1)),
        "right880 amplitude {}",
        amplitude(1, 1)
    );
    assert!(amplitude(0, 1) < 0.025);
    assert!(amplitude(1, 0) < 0.025);
}

#[test]
fn software_webm_actual_mcp_whole_root_lossy_picture_audio_clocks_retry_status_and_no_clobber() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let parent = fs::canonicalize(f.path("output.webm").parent().unwrap()).unwrap();
    let wave = parent.join("generated-stereo.wav");
    source(&wave);
    let info = ct_media::probe(&wave).unwrap();
    assert_eq!(info.audio.len(), 1);
    let stream = info.audio[0].index;
    let wave_bytes = fs::read(&wave).unwrap();
    let wave_modified = fs::metadata(&wave).unwrap().modified().unwrap();
    let child = ClipId(701);
    let mut group = None;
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
        project.media.push(MediaItem {
            id: MediaId(901),
            path: wave.clone(),
            name: "Generated stereo tones".into(),
            info,
            cursor: None,
            provenance: None,
        });
        project.timeline.add_track(1);
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(1000),
                    ClipSource::Media {
                        media: MediaId(901),
                        video_stream: None,
                        audio_stream: Some(stream),
                    },
                    Time::ZERO,
                    Some(Time::from_millis(1000)),
                ),
            )
            .unwrap();
        let mut nested = Timeline::with_tracks(1);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(250),
            ClipSource::Color([0, 255, 0, 255]),
            Time::ZERO,
            None,
        );
        clip.id = child;
        nested.insert_clip(0, clip).unwrap();
        project.timeline.add_track(2);
        group = Some(
            project
                .timeline
                .insert_clip(
                    2,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(250),
                        ClipSource::Group(Box::new(Group::new(nested))),
                        Time::ZERO,
                        Some(Time::from_millis(250)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[2].hidden = true;
        project
            .timeline
            .add_marker(Time(17), "No WebM chapter output");
    });
    let saved = parent.join("accepted-project.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let saved_bytes = fs::read(&saved).unwrap();
    let saved_modified = fs::metadata(&saved).unwrap().modified().unwrap();
    assert!(f.app.doc.editor.focus(vec![group.unwrap()]));
    f.app.set_selection(vec![child]);
    f.app.state.playhead = Time::from_millis(117) + Time(7);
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
    let output = parent.join("approved.webm");
    crate::automation::grant_software_webm(&mut f.app, output.clone());
    assert!(f.app.automation.view().error.is_none());
    assert_eq!(
        f.app.automation.view().export_profile,
        Some(ExportGrantProfile::SoftwareWebm)
    );
    let (grant, profile) = grants(&mut f, &send, &replies, &mut sequence);
    let grant = grant.unwrap();
    assert_eq!(profile, Some(ExportGrantProfile::SoftwareWebm));
    assert!(!output.exists());
    let absent = next(
        &mut sequence,
        Some(&current),
        Command::ExportStart {
            grant: U64(u64::MAX),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &absent)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    let stale = next(&mut sequence, None, Command::ExportStart { grant });
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(
        grants(&mut f, &send, &replies, &mut sequence),
        (Some(grant), Some(ExportGrantProfile::SoftwareWebm))
    );
    assert!(!output.exists());
    assert!(!f.app.automation.is_busy());
    let start = next(
        &mut sequence,
        Some(&current),
        Command::ExportStart { grant },
    );
    for field in ["path", "profile", "options", "codec", "range"] {
        let mut wire = call(101, &start);
        wire["params"]["arguments"]["command"][field] = json!("client may not choose");
        send.send(lines(&[wire])).unwrap();
        assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    }
    let started = exchange(&mut f, &send, &replies, &start);
    let Outcome::Job { job, .. } = started.result.as_ref().unwrap() else {
        panic!("owned software WebM job")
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
        assert!(Instant::now() < until, "WebM worker did not retire");
        thread::sleep(Duration::from_millis(5));
    }
    let status = next(&mut sequence, Some(&current), Command::JobStatus { job });
    assert!(
        matches!(exchange(&mut f,&send,&replies,&status).result,Ok(Outcome::Job{state,error:None,completed_frames:Some(U64(10)),total_frames:Some(U64(10)),..})if state=="completed")
    );
    native(&output);
    let bytes = fs::read(&output).unwrap();
    assert_eq!(exchange(&mut f, &send, &replies, &start), started);
    assert_eq!(fs::read(&output).unwrap(), bytes);
    let cancel = next(&mut sequence, Some(&current), Command::JobCancel { job });
    let terminal = exchange(&mut f, &send, &replies, &cancel);
    assert!(matches!(&terminal.result,Ok(Outcome::Job{state,..})if state=="completed"));
    assert_eq!(exchange(&mut f, &send, &replies, &cancel), terminal);
    crate::automation::grant_software_webm(&mut f.app, output.clone());
    assert!(f.app.automation.view().error.is_some());
    let late = parent.join("late.webm");
    crate::automation::grant_software_webm(&mut f.app, late.clone());
    let (late_grant, profile) = grants(&mut f, &send, &replies, &mut sequence);
    assert_eq!(profile, Some(ExportGrantProfile::SoftwareWebm));
    let sentinel = b"late output occupant remains";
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
    assert_eq!(
        grants(&mut f, &send, &replies, &mut sequence),
        (late_grant, Some(ExportGrantProfile::SoftwareWebm))
    );
    assert_eq!(fs::read(late).unwrap(), sentinel);
    assert_eq!(fs::read(&output).unwrap(), bytes);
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
    assert_eq!(fs::read(&wave).unwrap(), wave_bytes);
    assert_eq!(
        fs::metadata(&wave).unwrap().modified().unwrap(),
        wave_modified
    );
    assert_eq!(fs::read(&saved).unwrap(), saved_bytes);
    assert_eq!(
        fs::metadata(&saved).unwrap().modified().unwrap(),
        saved_modified
    );
    assert_eq!(fs::read_dir(parent).unwrap().count(), 4);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
