//! Resize requests must only invalidate video, including already queued exact frames.

use super::*;
use crate::ffmpeg_tools;
use std::time::Instant;

#[path = "../../tests/player_resize/fixture.rs"]
mod fixture;

#[test]
fn resize_rejects_stale_exact_frames_without_audio_commands_or_noop_churn() {
    let fixture = fixture::Fixture::new();
    let info = ct_media::probe(&fixture.path).unwrap();
    let mut player = MediaPlayer::open(&fixture.path, &info, None, || {});
    let until = Instant::now() + Duration::from_secs(5);
    while player.current_frame().is_none() {
        assert!(player.update().is_empty());
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    let (tx, rx) = unbounded();
    player.audio_tx = Some(tx);
    let original_generation = player.generation;
    let serial = player.frame_serial;

    player.set_max_frame_size(Some((0, 0)));
    assert!(
        player.generation > original_generation,
        "a changed size must supersede queued video"
    );
    let resized_generation = player.generation;
    player.set_max_frame_size(Some((1, 1)));
    player.set_max_frame_size(Some((0, 1)));
    assert_eq!(
        player.generation, resized_generation,
        "equivalent decoder sizes must not resynchronize again"
    );
    assert!(rx.is_empty(), "video resize must not request an audio seek");
    assert_eq!(player.position(), Time::ZERO);
    assert!(!player.is_playing());

    // Model an old exact seek completion arriving after the new request. Even an
    // exact frame is stale: the sentinel must never replace the visible picture.
    player.next = Some(QueuedFrame {
        generation: original_generation,
        exact: true,
        due: Time::ZERO,
        frame: VideoFrame {
            pts: Time::from_millis(999),
            width: 1,
            height: 1,
            rgba: vec![255, 0, 255, 255],
        },
    });
    assert!(player.update().is_empty());
    assert_ne!(
        player.current_frame().unwrap().0.pts,
        Time::from_millis(999)
    );
    assert!(player.frame_serial == serial || player.current_frame().unwrap().0.pts == Time::ZERO);
    let until = Instant::now() + Duration::from_secs(5);
    while player.current_frame().unwrap().0.width != 1 {
        assert!(player.update().is_empty());
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    let serial = player.frame_serial;
    player.set_max_frame_size(Some((1, 1)));
    assert_eq!(player.generation, resized_generation);
    assert!(player.update().is_empty());
    assert_eq!(player.frame_serial, serial);
    assert!(rx.is_empty());
    drop(player);
    fixture.cleanup();
}
