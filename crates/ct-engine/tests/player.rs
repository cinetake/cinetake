//! Player tests with a wall clock (no audio device needed).

use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::time::{Duration, Instant};

use ct_engine::MediaPlayer;
use ct_model::{FrameRate, Time};

fn gray_ramp() -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("engine-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("gray_ramp_long.mkv");
    if !out.exists() {
        // Tests run in parallel: write to a private file and move it into place.
        let tmp = dir.join(
            format!("tmp-{:?}-gray_ramp_long.mkv", std::thread::current().id())
                .replace(['(', ')'], ""),
        );
        // 90 frames at 30 fps; frame N has luma 16 + 2N.
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg("nullsrc=s=64x48:r=30:d=3,geq=lum='16+N*2':cb=128:cr=128")
            .args(["-c:v", "ffv1", "-pix_fmt", "yuv420p"])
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

fn frame_index(rgb: u8) -> i64 {
    (0..90)
        .min_by_key(|n| {
            let expected = ((2.0 * *n as f64) * 255.0 / 219.0).round() as i64;
            (expected - rgb as i64).abs()
        })
        .unwrap()
}

fn wait_for(player: &mut MediaPlayer, mut done: impl FnMut(&MediaPlayer) -> bool) {
    let start = Instant::now();
    loop {
        player.update();
        if done(player) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "timed out; showing frame {:?} at {:?}",
            shown_index(player),
            player.current_frame().map(|(f, _)| f.pts)
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Index of the displayed frame, from its timestamp (MKV rounds to 1 ms), after
/// checking that the picture content matches within one luma step.
fn shown_index(player: &MediaPlayer) -> Option<i64> {
    player.current_frame().map(|(f, _)| {
        let index = (f.pts.as_seconds() * 30.0).round() as i64;
        let by_content = frame_index(f.pixel(f.width / 2, f.height / 2)[0]);
        assert!(
            (index - by_content).abs() <= 1,
            "pts says {index}, content says {by_content}"
        );
        index
    })
}

#[test]
fn paused_seek_shows_exact_frame() {
    let path = gray_ramp();
    let info = ct_media::probe(&path).unwrap();
    let mut player = MediaPlayer::open(&path, &info, None, || {});
    wait_for(&mut player, |p| shown_index(p) == Some(0));
    for n in [45, 3, 89, 60] {
        player.seek(FrameRate::FPS_30.time_of_frame(n));
        wait_for(&mut player, |p| shown_index(p) == Some(n));
        assert!(!player.is_playing());
    }
}

#[test]
fn playback_follows_the_clock_and_stops_at_the_end() {
    let path = gray_ramp();
    let info = ct_media::probe(&path).unwrap();
    let mut player = MediaPlayer::open(&path, &info, None, || {});
    player.seek(Time::from_seconds(2.0));
    wait_for(&mut player, |p| shown_index(p) == Some(60));
    player.play();
    // Simulate the UI loop (~60 updates per second).
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(400) {
        player.update();
        std::thread::sleep(Duration::from_millis(16));
    }
    player.update();
    let position = player.position();
    let shown = shown_index(&player).unwrap();
    let expected = FrameRate::FPS_30.frame_at(position);
    assert!(
        (shown - expected).abs() <= 2,
        "shown {shown}, clock frame {expected}"
    );
    // Runs to the end (3 s) and pauses there.
    wait_for(&mut player, |p| !p.is_playing());
    assert_eq!(player.position(), player.duration());
    assert!(shown_index(&player).unwrap() >= 88);
}

/// Needs a real sound device: `cargo test -p ct-engine -- --ignored`.
#[test]
#[ignore = "needs an audio output device"]
fn audio_clock_drives_playback() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("engine-fixtures");
    let path = dir.join("av.mkv");
    if !path.exists() {
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "lavfi", "-i", "testsrc2=s=320x240:r=30:d=3"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=44100:duration=3,volume=0.1",
            ])
            .args(["-c:v", "ffv1", "-c:a", "flac", "-shortest"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let info = ct_media::probe(&path).unwrap();
    let output = ct_audio::open_default_output().expect("audio device");
    let mut player = MediaPlayer::open(&path, &info, Some(output), || {});
    wait_for(&mut player, |p| p.current_frame().is_some());
    player.play();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(700) {
        player.update();
        std::thread::sleep(Duration::from_millis(16));
    }
    let position = player.position();
    // The audio clock starts once the first samples reach the device.
    assert!(
        position > Time::from_millis(400) && position < Time::from_millis(800),
        "{position:?}"
    );
    let (frame, _) = player.current_frame().unwrap();
    assert!(
        (frame.pts - position).abs() < Time::from_millis(100),
        "video {:?} vs clock {position:?}",
        frame.pts
    );
}
