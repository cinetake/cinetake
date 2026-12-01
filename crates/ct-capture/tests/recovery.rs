use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use ct_capture::recovery::{RecoveryState, RecoveryWarning, Registry};
use ct_media::{
    AudioSettings, AudioStream, InputFormat, MediaWriter, RateControl, VideoSettings, VideoStream,
};
use ct_model::{FrameRate, Time};

#[path = "recovery/dismiss.rs"]
mod dismiss;
#[path = "recovery/guards.rs"]
mod guards;

struct Directory(PathBuf);
impl Directory {
    fn new(name: &str) -> Self {
        static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "recovery-{name}-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn registry(&self) -> Registry {
        Registry::new(self.0.join("app data"))
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn streams() -> (Vec<VideoStream>, Vec<AudioStream>) {
    let videos = [("Screen", 64, 48), ("Webcam", 32, 24)]
        .into_iter()
        .map(|(title, width, height)| VideoStream {
            settings: VideoSettings {
                encoder: "libx264".into(),
                width,
                height,
                frame_rate: FrameRate::new(10, 1),
                rate: RateControl::Quality(18),
                keyframe_interval: Some(10),
                preset: Some("ultrafast".into()),
            },
            title: Some(title.into()),
            input: InputFormat::Rgba,
        })
        .collect();
    let audio = ["Microphone", "System audio"]
        .into_iter()
        .map(|title| AudioStream {
            settings: AudioSettings {
                encoder: "aac".into(),
                sample_rate: 48000,
                channels: 2,
                bitrate: Some(128000),
            },
            title: Some(title.into()),
        })
        .collect();
    (videos, audio)
}

fn write_samples(writer: &mut MediaWriter) {
    for frame in 0..20 {
        writer
            .write_video_to(0, &[20, 40, 220, 255].repeat(64 * 48), 64, 48)
            .unwrap();
        writer
            .write_video_to(1, &[20, 210, 30, 255].repeat(32 * 24), 32, 24)
            .unwrap();
        for track in 0..2 {
            let samples: Vec<f32> = (0..4800)
                .flat_map(|i| {
                    let phase =
                        (frame * 4800 + i) as f32 / 48000.0 * (220.0 + track as f32 * 660.0);
                    let sample = (phase * std::f32::consts::TAU).sin() * 0.25;
                    [sample, sample]
                })
                .collect();
            writer.write_audio_to(track, &samples).unwrap();
        }
    }
}

fn cursor(path: &Path, damaged: bool) {
    use std::io::Write;
    let mut file = fs::File::create(path).unwrap();
    file.write_all(
        b"{\"kind\":\"header\",\"version\":1,\"width\":64,\"height\":48}\n\
        {\"kind\":\"move\",\"t\":0,\"x\":12,\"y\":20,\"image\":0}\n\
        {\"kind\":\"click\",\"t\":0,\"x\":12,\"y\":20,\"button\":\"Left\",\"down\":true}\n\
        {\"kind\":\"key\",\"t\":0,\"keys\":\"Ctrl+S\"}\n\
        {\"kind\":\"marker\",\"t\":0,\"label\":\"Saved prefix\"}\n",
    )
    .unwrap();
    if damaged {
        file.write_all(b"{\"kind\":\"move\",\"t\":").unwrap();
    }
    file.sync_all().unwrap();
}

#[test]
fn a_live_session_and_its_clones_are_never_offered() {
    let directory = Directory::new("lease");
    let registry = directory.registry();
    let session = registry
        .begin(&directory.0.join("old recording folder/clip.mkv"))
        .unwrap();
    let id = session.id().to_owned();
    let clone = session.clone();
    assert!(registry.discover().unwrap().is_empty());
    assert_eq!(
        registry.claim(&id).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    drop(session);
    assert!(registry.discover().unwrap().is_empty());
    drop(clone);
    let found = Registry::new(directory.0.join("app data"))
        .discover()
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].state, RecoveryState::Interrupted);
    assert!(found[0].output.ends_with("old recording folder/clip.mkv"));
}

#[test]
fn final_publication_and_acknowledgement_are_idempotent_and_never_clobber() {
    let directory = Directory::new("publish");
    let registry = directory.registry();
    let output = directory.0.join("output.mkv");
    let session = registry.begin(&output).unwrap();
    let id = session.id().to_owned();
    let (video, audio) = streams();
    let mut writer = MediaWriter::create_recording(&session.paths().media, &video, &audio).unwrap();
    write_samples(&mut writer);
    writer.finish().unwrap();
    cursor(&session.paths().cursor, false);
    let original = fs::read(&session.paths().media).unwrap();
    let published = session.finish().unwrap();
    assert_eq!(session.finish().unwrap(), published);
    assert_eq!(fs::read(&output).unwrap(), original);
    assert_eq!(
        registry.begin(&output).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    drop(published);
    drop(session);
    assert_eq!(
        registry.discover().unwrap()[0].state,
        RecoveryState::PendingImport
    );
    let session = registry.claim(&id).unwrap();
    let recovered = session.recover(&AtomicBool::new(false)).unwrap();
    assert_eq!(recovered.path, output);
    recovered.acknowledge().unwrap();
    recovered.acknowledge().unwrap();
    drop(recovered);
    drop(session);
    assert!(registry.discover().unwrap().is_empty());
    assert_eq!(fs::read(&output).unwrap(), original);
}

#[test]
fn cancellation_and_failed_publication_preserve_originals_and_existing_targets() {
    let directory = Directory::new("cancel");
    let registry = directory.registry();
    let output = directory.0.join("output.mkv");
    let session = registry.begin(&output).unwrap();
    let id = session.id().to_owned();
    let paths = session.paths().clone();
    let (video, audio) = streams();
    let mut writer = MediaWriter::create_recording(&paths.media, &video, &audio).unwrap();
    write_samples(&mut writer);
    writer.finish().unwrap();
    cursor(&paths.cursor, false);
    let source = fs::read(&paths.media).unwrap();
    fs::write(&output, b"existing destination").unwrap();
    assert!(session.finish().is_err());
    assert_eq!(fs::read(&output).unwrap(), b"existing destination");
    assert_eq!(fs::read(&paths.media).unwrap(), source);
    assert!(session.discard().is_err());
    drop(session);
    let session = registry.claim(&id).unwrap();
    assert!(session.recover(&AtomicBool::new(true)).is_err());
    assert_eq!(fs::read(&paths.media).unwrap(), source);
    let recovered = session.recover(&AtomicBool::new(false)).unwrap();
    assert_ne!(recovered.path, output);
    assert_eq!(fs::read(&output).unwrap(), b"existing destination");
    assert_eq!(fs::read(&paths.media).unwrap(), source);
}

#[test]
fn corrupt_and_oversized_descriptors_remain_visible_without_blocking_other_sessions() {
    let directory = Directory::new("descriptor");
    let registry = directory.registry();
    let first = registry.begin(&directory.0.join("a.mkv")).unwrap();
    let second = registry.begin(&directory.0.join("b.mkv")).unwrap();
    let first_path = directory
        .0
        .join("app data")
        .join(first.id())
        .join("session.json");
    let second_path = directory
        .0
        .join("app data")
        .join(second.id())
        .join("session.json");
    drop(first);
    drop(second);
    fs::write(&first_path, b"{").unwrap();
    fs::write(&second_path, vec![b' '; 65 * 1024]).unwrap();
    let candidates = registry.discover().unwrap();
    assert_eq!(candidates.len(), 2);
    assert!(
        candidates
            .iter()
            .all(|c| matches!(c.state, RecoveryState::Unavailable(_)))
    );
    assert_eq!(fs::read(first_path).unwrap(), b"{");
    assert!(registry.claim("../outside").is_err());
}

#[test]
fn a_torn_journal_is_repaired_but_a_missing_published_copy_cannot_be_acknowledged() {
    use std::io::Write;
    let directory = Directory::new("journal");
    let registry = directory.registry();
    let session = registry.begin(&directory.0.join("output.mkv")).unwrap();
    let id = session.id().to_owned();
    let (video, audio) = streams();
    let mut writer = MediaWriter::create_recording(&session.paths().media, &video, &audio).unwrap();
    write_samples(&mut writer);
    writer.finish().unwrap();
    cursor(&session.paths().cursor, false);
    drop(session);
    let journal = registry.root().join(&id).join("journal.jsonl");
    fs::OpenOptions::new()
        .append(true)
        .open(journal)
        .unwrap()
        .write_all(b"{\"stage\":")
        .unwrap();
    let session = registry.claim(&id).unwrap();
    let recovered = session.recover(&AtomicBool::new(false)).unwrap();
    let output = recovered.path.clone();
    drop(recovered);
    drop(session);
    let session = registry.claim(&id).unwrap();
    assert_eq!(
        session.recover(&AtomicBool::new(false)).unwrap().path,
        output
    );
    fs::remove_file(output).unwrap();
    assert!(session.acknowledge().is_err());
    assert!(session.recover(&AtomicBool::new(false)).is_err());
    assert!(session.paths().media.is_file());
    drop(session);
    assert_eq!(registry.discover().unwrap().len(), 1);
}

#[test]
fn a_camera_frame_cannot_validate_an_empty_screen_recording() {
    let directory = Directory::new("empty-screen");
    let session = directory
        .registry()
        .begin(&directory.0.join("output.mkv"))
        .unwrap();
    let (mut video, _) = streams();
    video[1].settings.width = 320;
    video[1].settings.height = 240;
    let mut writer = MediaWriter::create_recording(&session.paths().media, &video, &[]).unwrap();
    for _ in 0..3 {
        writer
            .write_video_to(1, &[20, 210, 30, 255].repeat(320 * 240), 320, 240)
            .unwrap();
    }
    writer.finish().unwrap();
    cursor(&session.paths().cursor, false);
    assert!(
        session.finish().is_err(),
        "a camera image must not prove the screen track is playable"
    );
    assert!(!directory.0.join("output.mkv").exists());
    assert!(
        session.paths().media.is_file(),
        "all captured camera data is retained for the user"
    );
}

#[test]
fn killing_only_our_generated_child_recovers_all_streams_and_the_valid_sidecar_prefix() {
    use std::process::{Child, Command, Stdio};
    struct ChildGuard(Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let directory = Directory::new("Уникод space kill");
    let mut child = ChildGuard(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "recovery_child_process",
                "--ignored",
                "--nocapture",
            ])
            .env("CT_RECOVERY_CHILD_ROOT", &directory.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let start = std::time::Instant::now();
    while !directory.0.join("ready").exists() {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "child failed before checkpoint"
        );
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "child checkpoint timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let registry = directory.registry();
    assert!(
        registry.discover().unwrap().is_empty(),
        "never offer another live recorder"
    );
    child.0.kill().unwrap();
    assert!(!child.0.wait().unwrap().success());
    let candidates = registry.discover().unwrap();
    assert_eq!(candidates.len(), 1);
    let session = registry.claim(&candidates[0].id).unwrap();
    let original_media = fs::read(&session.paths().media).unwrap();
    let original_cursor = fs::read(&session.paths().cursor).unwrap();
    let recovered = session.recover(&AtomicBool::new(false)).unwrap();
    assert!(
        recovered
            .warnings
            .contains(&RecoveryWarning::SidecarTruncated)
    );
    assert_eq!(
        session.recover(&AtomicBool::new(false)).unwrap().path,
        recovered.path
    );
    assert_eq!(fs::read(&session.paths().media).unwrap(), original_media);
    assert_eq!(fs::read(&session.paths().cursor).unwrap(), original_cursor);
    let info = ct_media::probe(&recovered.path).unwrap();
    assert_eq!((info.video.len(), info.audio.len()), (2, 2));
    assert_eq!(info.video[0].title.as_deref(), Some("Screen"));
    assert_eq!(info.video[1].title.as_deref(), Some("Webcam"));
    assert_eq!(info.video[0].frame_rate, Some(FrameRate::new(10, 1)));
    let starts = |path: &Path| {
        let mut input = ct_media::ffmpeg::format::input(path).unwrap();
        let mut starts = vec![None; input.nb_streams() as usize];
        for (stream, packet) in input.packets() {
            if starts[stream.index()].is_none() {
                let base = stream.time_base();
                starts[stream.index()] = packet.pts().map(|time| {
                    Time::from_rational(
                        time,
                        i64::from(base.numerator()),
                        i64::from(base.denominator()),
                    )
                });
            }
        }
        starts
    };
    assert_eq!(
        starts(&session.paths().media),
        starts(&recovered.path),
        "stream offsets stay on one clock"
    );
    for (stream, channel) in [(0, 2), (1, 1)] {
        let mut decoder = ct_media::VideoDecoder::open(&recovered.path, Some(stream)).unwrap();
        let mut count = 0;
        while let Some(frame) = decoder.next_frame().unwrap() {
            assert!(frame.rgba[channel] > 150, "track content is preserved");
            count += 1;
        }
        assert_eq!(count, 20, "every acknowledged video frame must survive");
    }
    for (stream, frequency) in [(2, 220.0), (3, 880.0)] {
        let mut decoder =
            ct_media::AudioDecoder::open(&recovered.path, Some(stream), 48000, 2).unwrap();
        let mut samples = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            samples.extend(chunk.samples.as_chunks::<2>().0.iter().map(|pair| pair[0]));
        }
        assert!(samples.len() >= 90000, "flushed audio duration survives");
        let samples = &samples[4800..48000];
        let crossings = samples
            .windows(2)
            .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
            .count();
        let measured = crossings as f32 * 48000.0 / samples.len() as f32;
        assert!(
            (measured - frequency).abs() < 5.0,
            "stream {stream}: {measured} Hz"
        );
        let rms = (samples.iter().map(|sample| sample * sample).sum::<f32>()
            / samples.len() as f32)
            .sqrt();
        assert!(rms > 0.1, "the recovered stream is not silent");
    }
    let cursor =
        ct_model::cursor::CursorTrack::load(recovered.cursor_path.as_ref().unwrap()).unwrap();
    assert_eq!(
        (
            cursor.samples.len(),
            cursor.clicks.len(),
            cursor.keys.len(),
            cursor.markers.len()
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(cursor.markers[0].label, "Saved prefix");
    assert!(info.duration >= Time::from_seconds(1.9));
}

/// Invoked only by the parent test; it never records a physical device.
#[test]
#[ignore = "internal generated-source child, invoked by the crash-recovery parent test"]
fn recovery_child_process() {
    use std::io::Read;
    let directory = PathBuf::from(
        std::env::var_os("CT_RECOVERY_CHILD_ROOT").expect("parent supplies isolated root"),
    );
    let registry = Registry::new(directory.join("app data"));
    let session = registry
        .begin(&directory.join("recordings/Generated.mkv"))
        .unwrap();
    let (video, audio) = streams();
    let mut writer = MediaWriter::create_recording(&session.paths().media, &video, &audio).unwrap();
    write_samples(&mut writer);
    cursor(&session.paths().cursor, true);
    let progress = writer.checkpoint_recording().unwrap();
    assert_eq!(progress.streams[0].packets, 20);
    assert_eq!(progress.streams[1].packets, 20);
    let cursor_bytes = fs::metadata(&session.paths().cursor).unwrap().len();
    session.checkpoint(&progress, Some(cursor_bytes)).unwrap();
    fs::write(directory.join("ready"), b"flushed").unwrap();
    let mut byte = [0_u8; 1];
    let _ = std::io::stdin().read(&mut byte);
    panic!("parent must terminate the child without running writer.finish");
}

/// Two instances that start in the same second choose the same name. The second
/// take is published beside the first instead of being refused, and a name whose
/// sidecar alone is taken is skipped without leaving its media name behind.
#[test]
fn a_take_whose_name_was_taken_meanwhile_is_published_beside_it() {
    let directory = Directory::new("same-second");
    let registry = directory.registry();
    let output = directory.0.join("Recording 2026-11-30 01-32-04.mkv");
    let first = registry.begin(&output).unwrap();
    let second = registry.begin(&output).unwrap();
    let third = registry.begin(&output).unwrap();
    let (video, audio) = streams();
    let mut originals = Vec::new();
    for session in [&first, &second, &third] {
        let mut writer =
            MediaWriter::create_recording(&session.paths().media, &video, &audio).unwrap();
        write_samples(&mut writer);
        writer.finish().unwrap();
        cursor(&session.paths().cursor, false);
        originals.push(fs::read(&session.paths().media).unwrap());
    }
    let first_published = first.finish_unique().unwrap();
    assert_eq!(first_published.path, output);

    let second_published = second.finish_unique().unwrap();
    let second_path = directory.0.join("Recording 2026-11-30 01-32-04 (2).mkv");
    assert_eq!(second_published.path, second_path);
    assert_eq!(
        second_published.cursor_path.as_deref(),
        Some(
            directory
                .0
                .join("Recording 2026-11-30 01-32-04 (2).ctcursor")
                .as_path()
        )
    );
    assert_eq!(
        fs::read(&output).unwrap(),
        originals[0],
        "the first take is kept"
    );
    assert_eq!(fs::read(&second_path).unwrap(), originals[1]);

    // Only the sidecar of "(3)" is taken: "(3)" must not keep a media file.
    let foreign = directory
        .0
        .join("Recording 2026-11-30 01-32-04 (3).ctcursor");
    fs::write(&foreign, b"someone else's sidecar").unwrap();
    let third_published = third.finish_unique().unwrap();
    let third_path = directory.0.join("Recording 2026-11-30 01-32-04 (4).mkv");
    assert_eq!(third_published.path, third_path);
    assert!(
        !directory
            .0
            .join("Recording 2026-11-30 01-32-04 (3).mkv")
            .exists()
    );
    assert_eq!(fs::read(&foreign).unwrap(), b"someone else's sidecar");
    assert_eq!(fs::read(&third_path).unwrap(), originals[2]);

    // The strict finish keeps refusing a taken name.
    assert_eq!(
        second.finish().unwrap().path,
        second_path,
        "already published"
    );
}
