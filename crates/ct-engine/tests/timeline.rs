//! Timeline playback and mixing against generated media.

use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ct_engine::TimelinePlayer;
use ct_engine::mixer::OfflineMixer;
use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};

mod preview;
use preview::Preview;

fn fixture(name: &str, args: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("engine-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(name);
    if !out.exists() {
        // Tests run in parallel: write to a private file and move it into place, so no
        // test ever opens a half-written fixture.
        let tmp = dir
            .join(format!("tmp-{:?}-{name}", std::thread::current().id()).replace(['(', ')'], ""));
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success());
        if std::fs::rename(&tmp, &out).is_err() {
            // Another test was faster (and may have the file open).
            let _ = std::fs::remove_file(&tmp);
        }
    }
    out
}

fn add_media(project: &mut Project, id: u64, path: PathBuf) -> MediaItem {
    let info = ct_media::probe(&path).unwrap();
    let item = MediaItem {
        id: MediaId(id),
        name: path.file_name().unwrap().to_string_lossy().into(),
        path,
        info,
        cursor: None,
        provenance: None,
    };
    project.media.push(item.clone());
    item
}

fn media_clip(item: &MediaItem, start: f64, source_in: f64, duration: f64) -> Clip {
    Clip::new(
        Time::from_seconds(start),
        Time::from_seconds(duration),
        ClipSource::Media {
            media: item.id,
            video_stream: item.info.video.first().map(|v| v.index),
            audio_stream: item.info.audio.first().map(|a| a.index),
        },
        Time::from_seconds(source_in),
        Some(item.info.duration),
    )
}

fn ramp() -> PathBuf {
    // 90 frames at 30 fps; frame N has luma 16 + 2N.
    fixture(
        "ramp90.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "nullsrc=s=64x48:r=30:d=3,geq=lum='16+N*2':cb=128:cr=128",
            "-c:v",
            "ffv1",
            "-pix_fmt",
            "yuv420p",
        ],
    )
}

fn flat() -> PathBuf {
    // 90 frames at 30 fps, all with luma 200.
    fixture(
        "flat90.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "nullsrc=s=64x48:r=30:d=3,geq=lum='200':cb=128:cr=128",
            "-c:v",
            "ffv1",
            "-pix_fmt",
            "yuv420p",
        ],
    )
}

fn tone() -> PathBuf {
    fixture(
        "tone2s.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=500:sample_rate=48000:duration=2",
        ],
    )
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

#[test]
fn offline_mixer_places_clips_in_time_with_volume() {
    let mut project = Project::default();
    let item = add_media(&mut project, 1, tone());
    let mut clip = media_clip(&item, 1.0, 0.0, 1.0);
    clip.audio.volume.value = 0.5;
    project.timeline.insert_clip(0, clip).unwrap();
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), 48_000);
    let mut out = vec![0.0f32; 48_000 * 3 * 2];
    // Render in small chunks like the real-time thread does.
    for (i, chunk) in out.chunks_mut(960).enumerate() {
        mixer.render(Time::from_samples(i as i64 * 480, 48_000), chunk);
    }
    let second = |s: usize| &out[s * 96_000..(s + 1) * 96_000];
    assert!(rms(second(0)) < 1e-6, "silence before the clip");
    let expected = 0.125 / 2f32.sqrt() * 0.5;
    assert!(
        (rms(&second(1)[2_000..94_000]) - expected).abs() < 0.005,
        "rms {}",
        rms(second(1))
    );
    assert!(rms(second(2)) < 1e-6, "silence after the clip");

    // A muted track is silent.
    project.timeline.tracks[0].muted = true;
    let mut mixer = OfflineMixer::new(Arc::new(project), 48_000);
    let mut muted = vec![0.0f32; 96_000];
    mixer.render(Time::from_seconds(1.0), &mut muted);
    assert!(rms(&muted) < 1e-6);
}

#[test]
fn offline_mixer_follows_source_in_point() {
    // A clip that starts 0.5 s into the source: its first sample equals the source
    // sample at 0.5 s.
    let mut project = Project::default();
    let item = add_media(&mut project, 1, tone());
    project
        .timeline
        .insert_clip(0, media_clip(&item, 0.0, 0.5, 1.0))
        .unwrap();
    let mut mixer = OfflineMixer::new(Arc::new(project), 48_000);
    let mut a = vec![0.0f32; 2_000];
    mixer.render(Time::ZERO, &mut a);

    let mut reference = ct_media::AudioDecoder::open(&tone(), None, 48_000, 2).unwrap();
    reference.seek(Time::from_seconds(0.5)).unwrap();
    let mut chunk = loop {
        let mut c = reference.next_chunk().unwrap().unwrap();
        if c.trim_before(Time::from_seconds(0.5), 48_000, 2) {
            break c;
        }
    };
    chunk.samples.truncate(2_000);
    let diff: f32 = a
        .iter()
        .zip(&chunk.samples)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max);
    assert!(diff < 1e-3, "max difference {diff}");
}

fn wait(player: &mut TimelinePlayer, mut done: impl FnMut(&TimelinePlayer) -> bool) {
    let start = Instant::now();
    loop {
        player.update();
        if done(player) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_shown_frame_keeps_the_player_settling_for_the_repaints_it_asked_for() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut project = Project::default();
    let item = add_media(&mut project, 1, ramp());
    let id = project
        .timeline
        .insert_clip(0, media_clip(&item, 0.0, 0.0, 2.0))
        .unwrap();
    let repaints = Arc::new(AtomicUsize::new(0));
    let counter = repaints.clone();
    let mut player = TimelinePlayer::new(Arc::new(project), None, move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    player.update();
    assert!(!player.is_settling(), "nothing delivered yet");
    player.seek(Time::from_seconds(0.5));
    wait(&mut player, |p| p.frame(id).is_some() && p.frames_ready());
    assert!(
        repaints.load(Ordering::SeqCst) >= 1,
        "the delivery asked for a frame"
    );
    assert!(
        player.is_settling(),
        "ready, but its repaints are still running"
    );
    player.update();
    assert!(player.is_settling());
    player.update();
    assert!(
        !player.is_settling(),
        "settled after two updates without deliveries"
    );
    assert!(player.frames_ready());
}

#[test]
fn timeline_player_decodes_visible_clips_at_their_source_times() {
    let mut project = Project::default();
    let item = add_media(&mut project, 1, ramp());
    // Track 0: ramp from source 1.0 s at timeline 0..2 s.
    let a = project
        .timeline
        .insert_clip(0, media_clip(&item, 0.0, 1.0, 2.0))
        .unwrap();
    // Track 1: ramp from source 0 at timeline 1..2 s.
    let b = project
        .timeline
        .insert_clip(1, media_clip(&item, 1.0, 0.0, 1.0))
        .unwrap();
    let mut player = TimelinePlayer::new(Arc::new(project), None, || {});

    player.seek(Time::from_seconds(1.5));
    wait(&mut player, |p| {
        p.frame(a).is_some() && p.frame(b).is_some() && p.frames_ready()
    });
    // Clip a shows source 2.5 s (frame 75), clip b source 0.5 s (frame 15).
    let luma = |p: &TimelinePlayer, id| p.frame(id).unwrap().rgba[(24 * 64 + 32) * 4] as f32;
    let expected = |frame: f32| (2.0 * frame) * 255.0 / 219.0;
    assert!(
        (luma(&player, a) - expected(75.0)).abs() <= 2.0,
        "a {}",
        luma(&player, a)
    );
    assert!(
        (luma(&player, b) - expected(15.0)).abs() <= 2.0,
        "b {}",
        luma(&player, b)
    );

    // Outside clip b only clip a is decoded.
    player.seek(Time::from_seconds(0.2));
    wait(&mut player, |p| p.frames_ready());
    assert!(player.frame(b).is_none());
}

#[test]
fn timeline_playback_advances_and_stops_at_the_end() {
    let mut project = Project::default();
    let item = add_media(&mut project, 1, ramp());
    let id = project
        .timeline
        .insert_clip(0, media_clip(&item, 0.0, 0.0, 1.0))
        .unwrap();
    let mut player = Preview::new(project);
    player.seek(Time::ZERO);
    wait(&mut player, |p| p.frame(id).is_some());
    player.play();
    let mut played = Time::ZERO;
    while played < Time::from_millis(300) {
        played += player.tick().1;
        std::thread::sleep(Duration::from_millis(1));
    }
    let frame = player.frame(id).unwrap();
    let shown = (frame.rgba[(24 * 64 + 32) * 4] as f32 * 219.0 / 255.0 / 2.0).round();
    let clock = (player.position().as_seconds() * 30.0) as f32;
    assert!(
        (shown - clock).abs() <= 3.0,
        "shown frame {shown}, clock frame {clock}"
    );
    let start = Instant::now();
    while player.is_playing() {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out");
        player.tick();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(player.position(), Time::from_seconds(1.0));
}

#[test]
fn the_next_project_plays_its_own_files() {
    // Ids restart in every project: clip 1 shows media 1 in both projects, from
    // different files.
    let project = |path: PathBuf| {
        let mut project = Project::default();
        let item = add_media(&mut project, 1, path);
        let id = project
            .timeline
            .insert_clip(0, media_clip(&item, 0.0, 0.0, 2.0))
            .unwrap();
        (project, id)
    };
    let (first, id) = project(ramp());
    let (second, second_id) = project(flat());
    assert_eq!(id, second_id);
    let luma = |p: &TimelinePlayer| p.frame(id).unwrap().rgba[(24 * 64 + 32) * 4] as f32;

    let mut player = TimelinePlayer::new(Arc::new(first), None, || {});
    player.seek(Time::from_seconds(0.5));
    wait(&mut player, |p| p.frame(id).is_some() && p.frames_ready());
    // Frame 15 of the ramp.
    assert!((luma(&player) - 30.0 * 255.0 / 219.0).abs() <= 2.0);

    player.set_project(Arc::new(second));
    player.seek(Time::from_seconds(0.5));
    wait(&mut player, |p| p.frame(id).is_some() && p.frames_ready());
    let expected = (200.0 - 16.0) * 255.0 / 219.0;
    assert!(
        (luma(&player) - expected).abs() <= 2.0,
        "luma {} instead of {expected}",
        luma(&player)
    );
}

#[test]
fn pictures_reach_the_compositor_premultiplied() {
    // A half transparent white picture, shrunk for the preview: the compositor draws
    // media frames as premultiplied images.
    let picture = fixture(
        "white-half.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=white@0.5:s=128x64,format=rgba",
            "-frames:v",
            "1",
        ],
    );
    let mut project = Project::default();
    let item = add_media(&mut project, 1, picture);
    let mut clip = media_clip(&item, 0.0, 0.0, 2.0);
    clip.source_len = None;
    let id = project.timeline.insert_clip(0, clip).unwrap();
    let mut player = TimelinePlayer::new(Arc::new(project), None, || {});
    player.set_max_frame_size(Some((64, 64)));
    player.seek(Time::from_seconds(0.5));
    wait(&mut player, |p| p.frame(id).is_some() && p.frames_ready());
    let frame = player.frame(id).unwrap();
    assert_eq!((frame.width, frame.height), (64, 32));
    for px in frame.rgba.as_chunks::<4>().0 {
        assert!(px[3].abs_diff(128) <= 1, "{px:?}");
        assert!(px[..3].iter().all(|&c| c.abs_diff(px[3]) <= 1), "{px:?}");
    }
}
