//! Actual authenticated whole-root MKV; picture/audio/clock criteria fixed before execution.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, ExportGrantProfile};
use ct_model::{Clip, ClipId, ClipSource, FrameRate, Group, MediaId, MediaItem, Timeline};
use std::{
    f64::consts::TAU,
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
        panic!("host MKV grant")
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
fn generate_audio(path: &std::path::Path) -> ct_model::MediaInfo {
    let settings = ct_media::AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: None,
    };
    let mut writer = ct_media::MediaWriter::create(path, None, Some(&settings), &[]).unwrap();
    let samples = (0..48_000)
        .flat_map(|index| {
            let t = index as f64 / 48_000.0;
            [
                (0.20 * (TAU * 440.0 * t).sin()) as f32,
                (0.10 * (TAU * 880.0 * t).sin()) as f32,
            ]
        })
        .collect::<Vec<_>>();
    writer.write_audio(&samples).unwrap();
    writer.finish().unwrap();
    ct_media::probe(path).unwrap()
}
fn native(path: &std::path::Path) {
    let bytes = fs::read(path).unwrap();
    // FFmpeg's input name is matroska,webm for both. The owned file's native
    // EBML DocType distinguishes this exact Matroska container from WebM.
    assert!(
        bytes[..bytes.len().min(256)]
            .windows(11)
            .any(|element| element == b"\x42\x82\x88matroska")
    );
    let info = ct_media::probe(path).unwrap();
    assert!(info.container.split(',').any(|name| name == "matroska"));
    assert_eq!(info.video.len(), 1);
    assert_eq!(info.audio.len(), 1);
    assert_eq!([info.video[0].width, info.video[0].height], [32, 24]);
    assert_eq!(info.video[0].codec, "h264");
    assert_eq!(info.video[0].frame_rate, Some(FrameRate::new(10, 1)));
    assert_eq!(
        (
            info.audio[0].codec.as_str(),
            info.audio[0].sample_rate,
            info.audio[0].channels
        ),
        ("aac", 48_000, 2)
    );
    assert!(
        info.duration >= Time::from_millis(900) && info.duration <= Time::from_millis(1200),
        "ordinary native duration: {:?}",
        info.duration
    );
    let header = ct_media::ffmpeg::format::input(path).unwrap();
    // Observe native starts; decoder picture/audio clocks below are relative to
    // each declared stream start, never a guessed zero container timestamp.
    for stream in header.streams() {
        println!(
            "MKV stream{} start{} TB{:?}",
            stream.index(),
            stream.start_time(),
            stream.time_base()
        );
    }
    assert_eq!(header.nb_chapters(), 1);
    let chapter = header.chapters().next().unwrap();
    assert_eq!(
        chapter.metadata().get("title"),
        Some("Retained MKV chapter")
    );
    let tb = chapter.time_base();
    assert_eq!(
        Time::from_rational(
            chapter.start(),
            tb.numerator().into(),
            tb.denominator().into()
        ),
        Time::from_millis(250)
    );
    assert_eq!(
        Time::from_rational(
            chapter.end(),
            tb.numerator().into(),
            tb.denominator().into()
        ),
        Time::from_millis(1000)
    );
    let mut decoder = ct_media::VideoDecoder::open(path, Some(info.video[0].index)).unwrap();
    let mut count = 0;
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!([frame.width, frame.height], [32, 24]);
        assert_eq!(frame.pts, Time::from_millis(count * 100));
        if count == 1 || count == 7 {
            let pixel = frame.pixel(16, 12);
            let (dominant, others) = if count == 1 {
                (pixel[0], [pixel[1], pixel[2]])
            } else {
                (pixel[2], [pixel[0], pixel[1]])
            };
            assert!(
                dominant > 180 && others.into_iter().all(|value| value < 60),
                "stream-relative frame{count}: {pixel:?}"
            );
        }
        count += 1;
    }
    assert_eq!(count, 10, "this submitted10fps/one-second fixture only");
    let mut decoder =
        ct_media::AudioDecoder::open(path, Some(info.audio[0].index), 48_000, 2).unwrap();
    let mut pcm = vec![None; 52_608];
    let (mut first, mut end, mut count) = (i64::MAX, i64::MIN, 0usize);
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        let start = chunk.pts.to_samples(48_000);
        first = first.min(start);
        end = end.max(start + chunk.frames(2) as i64);
        count += chunk.frames(2);
        let (frames, remainder) = chunk.samples.as_chunks::<2>();
        assert!(remainder.is_empty());
        for (offset, frame) in frames.iter().enumerate() {
            assert!(frame.iter().all(|value| value.is_finite()));
            let at = start + offset as i64;
            if at >= 0 {
                let slot = pcm
                    .get_mut(at as usize)
                    .expect("predeclared native AAC tail bound");
                assert!(slot.is_none());
                *slot = Some(*frame);
            }
        }
    }
    assert!(first >= -4608);
    assert!(
        end.abs_diff(48_000) <= 4608,
        "ordinary AAC presented end {end}"
    );
    assert!(count <= 52_608);
    for (channel, frequency, amplitude) in [(0, 440.0, 0.20), (1, 880.0, 0.10)] {
        let values = pcm[12_000..36_000]
            .iter()
            .map(|frame| f64::from(frame.expect("stream-relative middle must be covered")[channel]))
            .collect::<Vec<_>>();
        let rms =
            (values.iter().map(|value| value * value).sum::<f64>() / values.len() as f64).sqrt();
        assert!((rms / (amplitude / 2.0_f64.sqrt()) - 1.0).abs() < 0.20);
        assert!((values.iter().sum::<f64>() / values.len() as f64).abs() < 0.02);
        let (mut sine, mut cosine) = (0.0, 0.0);
        for (index, value) in values.iter().enumerate() {
            let phase = TAU * frequency * (12_000 + index) as f64 / 48_000.0;
            sine += value * phase.sin();
            cosine += value * phase.cos();
        }
        let correlation =
            (2.0 * (sine * sine + cosine * cosine)).sqrt() / (values.len() as f64 * rms);
        assert!(
            correlation > 0.92,
            "stereo channel{channel} tone correlation {correlation}"
        );
    }
}

#[test]
fn software_mkv_actual_mcp_exact_grant_nonroot_focus_native_av_chapters_retry_and_no_clobber() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let audio_source = f.path("generated-original-stereo.wav");
    let audio_info = generate_audio(&audio_source);
    let audio_index = audio_info.audio[0].index;
    let audio_duration = audio_info.duration;
    let audio_bytes = fs::read(&audio_source).unwrap();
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
            .add_marker(Time::from_millis(250), "Retained MKV chapter");
        project.media.push(MediaItem {
            id: MediaId(901),
            path: audio_source.clone(),
            name: "Generated original stereo".into(),
            info: audio_info,
            cursor: None,
            provenance: None,
        });
        project.timeline.add_track(2);
        project
            .timeline
            .insert_clip(
                2,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(1000),
                    ClipSource::Media {
                        media: MediaId(901),
                        video_stream: None,
                        audio_stream: Some(audio_index),
                    },
                    Time::ZERO,
                    Some(audio_duration),
                ),
            )
            .unwrap();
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
    let destination = parent.join("host-approved.mkv");
    crate::automation::grant_software_mkv(&mut f.app, destination.clone());
    assert!(f.app.automation.view().error.is_none());
    assert_eq!(
        f.app.automation.view().export_profile,
        Some(ExportGrantProfile::SoftwareMkv)
    );
    let (grant, profile) = grants(&mut f, &send, &replies, &mut sequence);
    let grant = grant.unwrap();
    assert_eq!(profile, Some(ExportGrantProfile::SoftwareMkv));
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
        panic!("shared owned MKV job")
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
        assert!(Instant::now() < until, "MKV worker did not retire");
        thread::sleep(Duration::from_millis(5));
    }
    let status = next(&mut sequence, Some(&current), Command::JobStatus { job });
    assert!(
        matches!(exchange(&mut f,&send,&replies,&status).result,Ok(Outcome::Job{state,error:None,completed_frames:Some(U64(10)),total_frames:Some(U64(10)),..})if state=="completed")
    );
    assert!(!f.app.automation.is_busy());
    native(&destination);
    let mkv_bytes = fs::read(&destination).unwrap();
    assert_eq!(exchange(&mut f, &send, &replies, &start), started);
    assert_eq!(fs::read(&destination).unwrap(), mkv_bytes);
    let cancel = next(&mut sequence, Some(&current), Command::JobCancel { job });
    let terminal = exchange(&mut f, &send, &replies, &cancel);
    assert!(matches!(&terminal.result,Ok(Outcome::Job{state,..})if state=="completed"));
    assert_eq!(exchange(&mut f, &send, &replies, &cancel), terminal);
    assert_eq!(fs::read(&destination).unwrap(), mkv_bytes);
    crate::automation::grant_software_mkv(&mut f.app, destination.clone());
    assert!(f.app.automation.view().error.is_some());
    assert_eq!(fs::read(&destination).unwrap(), mkv_bytes);
    let late = parent.join("late-occupant.mkv");
    crate::automation::grant_software_mkv(&mut f.app, late.clone());
    let (late_grant, profile) = grants(&mut f, &send, &replies, &mut sequence);
    assert_eq!(profile, Some(ExportGrantProfile::SoftwareMkv));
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
        (late_grant, Some(ExportGrantProfile::SoftwareMkv))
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
    assert_eq!(fs::read(&audio_source).unwrap(), audio_bytes);
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 4);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
