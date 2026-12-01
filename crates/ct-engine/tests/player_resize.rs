//! Native video resize and original audio continuity without an output device.

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::time::{Duration, Instant};

use ct_engine::MediaPlayer;
use ct_media::{AudioDecoder, VideoDecoder};
use ct_model::Time;

#[path = "player_resize/fixture.rs"]
mod fixture;
use fixture::Fixture;

fn wait(player: &mut MediaPlayer, mut done: impl FnMut(&MediaPlayer) -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(player.update().is_empty());
        if done(player) {
            return;
        }
        assert!(
            Instant::now() < until,
            "decoder did not publish the requested frame"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn size(player: &MediaPlayer) -> Option<(u32, u32)> {
    player.current_frame().map(|(f, _)| (f.width, f.height))
}

#[test]
fn paused_size_changes_refresh_the_same_frame_without_another_seek() {
    let fixture = Fixture::new();
    let info = ct_media::probe(&fixture.path).unwrap();
    let mut player = MediaPlayer::open(&fixture.path, &info, None, || {});
    let at = Time::from_millis(600);
    player.seek(at);
    wait(&mut player, |p| {
        p.current_frame().is_some_and(|(f, _)| f.pts == at)
    });
    assert_eq!(size(&player), Some((160, 80)));
    let mut reference = VideoDecoder::open(&fixture.path, Some(info.video[0].index)).unwrap();
    reference.set_premultiplied(true);

    for (requested, expected) in [
        (Some((40, 40)), (40, 20)),
        (Some((120, 100)), (120, 60)),
        (Some((32, 16)), (32, 16)),
        (None, (160, 80)),
    ] {
        let old_serial = player.current_frame().unwrap().1;
        player.set_max_frame_size(requested);
        wait(&mut player, |p| {
            size(p) == Some(expected) && p.current_frame().unwrap().1 > old_serial
        });
        let (shown, _) = player.current_frame().unwrap();
        reference.set_max_output_size(requested);
        let expected_frame = reference.frame_at(at).unwrap().unwrap();
        assert_eq!(shown.pts, at);
        assert_eq!(shown.rgba, expected_frame.rgba);
        assert_eq!(player.position(), at);
        assert!(!player.is_playing());
    }
    drop(reference);
    drop(player);
    fixture.cleanup();
}

#[test]
fn video_resize_preserves_playing_audio_samples_and_the_audio_clock() {
    const RATE: u32 = 48_000;
    const FRAMES: usize = 2_400;
    let fixture = Fixture::new();
    let info = ct_media::probe(&fixture.path).unwrap();
    let mut reference =
        AudioDecoder::open(&fixture.path, Some(info.audio[0].index), RATE, 2).unwrap();
    let mut expected = Vec::new();
    while expected.len() < FRAMES * 2 * 3 {
        expected.extend(reference.next_chunk().unwrap().unwrap().samples);
    }
    assert!(expected.iter().any(|v| v.abs() > 0.1));
    drop(reference);
    let (output, sink, mut device) = ct_audio::manual_output(RATE);
    let mut player = MediaPlayer::open(&fixture.path, &info, Some((output, sink)), || {});
    wait(&mut player, |p| {
        size(p) == Some((160, 80)) && device.ready_frames() >= FRAMES * 3
    });
    let cleared = device.cleared_at();
    player.play();
    let mut played = vec![0.0; FRAMES * 2];
    device.pull(&mut played);
    assert_eq!(played, expected[..FRAMES * 2]);
    assert_eq!(player.position(), Time::from_millis(50));

    player.set_max_frame_size(Some((80, 40)));
    wait(&mut player, |p| size(p) == Some((80, 40)));
    assert!(player.is_playing());
    assert_eq!(player.position(), Time::from_millis(50));
    assert_eq!(device.cleared_at(), cleared);
    device.pull(&mut played);
    assert_eq!(played, expected[FRAMES * 2..FRAMES * 4]);
    assert_eq!(player.position(), Time::from_millis(100));

    player.pause();
    player.set_max_frame_size(None);
    wait(&mut player, |p| size(p) == Some((160, 80)));
    assert!(!player.is_playing());
    assert_eq!(player.position(), Time::from_millis(100));
    assert_eq!(device.cleared_at(), cleared);
    device.pull(&mut played);
    assert!(played.iter().all(|v| *v == 0.0));
    assert_eq!(player.position(), Time::from_millis(100));
    player.play();
    device.pull(&mut played);
    assert_eq!(played, expected[FRAMES * 4..FRAMES * 6]);
    assert_eq!(player.position(), Time::from_millis(150));
    drop(player);
    fixture.cleanup();
}
