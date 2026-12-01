use super::fixture::{Fixture, wait};
use ct_engine::MediaPlayer;
use ct_engine::preview_sources::{PreviewEvent, PreviewFailure};
use ct_media::AudioDecoder;
use ct_model::Time;
use std::sync::Arc;

#[test]
fn media_proxy_switch_preserves_original_pcm_clock_and_playing_state() {
    const RATE: u32 = 48_000;
    const FRAMES: usize = 2400;
    let fixture = Fixture::new();
    let (proxy, _) = fixture.proxy(0);
    let mut reference = AudioDecoder::open(&fixture.source, Some(1), RATE, 2).unwrap();
    let mut expected = Vec::new();
    while expected.len() < FRAMES * 6 {
        expected.extend(reference.next_chunk().unwrap().unwrap().samples);
    }
    let (output, sink, mut device) = ct_audio::manual_output(RATE);
    let mut player = MediaPlayer::open(&fixture.source, &fixture.info, Some((output, sink)), || {});
    wait(|| {
        assert!(player.update().is_empty());
        player.current_frame().is_some() && device.ready_frames() >= FRAMES * 3
    });
    let cleared = device.cleared_at();
    player.play();
    let mut actual = vec![0.0; FRAMES * 2];
    device.pull(&mut actual);
    assert_eq!(actual, expected[..FRAMES * 2]);
    assert_eq!(player.position(), Time::from_millis(50));
    player.set_preview_source(Some(proxy)).unwrap();
    assert!(player.current_frame().is_none());
    wait(|| {
        assert!(player.update().is_empty());
        player.current_frame().is_some()
    });
    assert_eq!(player.current_frame().unwrap().0.width, 1280);
    assert!(player.is_playing());
    assert_eq!(player.position(), Time::from_millis(50));
    assert_eq!(device.cleared_at(), cleared);
    device.pull(&mut actual);
    assert_eq!(actual, expected[FRAMES * 2..FRAMES * 4]);
    player.pause();
    let at = player.position();
    player.set_preview_source(None).unwrap();
    wait(|| {
        assert!(player.update().is_empty());
        player.current_frame().is_some()
    });
    assert_eq!(player.current_frame().unwrap().0.width, 1600);
    assert!(!player.is_playing());
    assert_eq!(player.position(), at);
    assert_eq!(device.cleared_at(), cleared);
    player.play();
    device.pull(&mut actual);
    assert_eq!(actual, expected[FRAMES * 4..FRAMES * 6]);
    assert_eq!(player.position(), Time::from_millis(150));
}

#[test]
fn failed_representation_falls_back_once_and_requires_a_new_descriptor_to_retry() {
    let fixture = Fixture::new();
    let (valid, index) = fixture.proxy(0);
    let missing = fixture.binding(0, fixture.path("missing.mkv"), index, Arc::new(()));
    let mut player = MediaPlayer::open(&fixture.source, &fixture.info, None, || {});
    player.seek(Time::from_millis(600));
    wait(|| {
        player.update();
        player.current_frame().is_some()
    });
    player.set_preview_source(Some(missing.clone())).unwrap();
    let mut event = None;
    wait(|| {
        player.update();
        event = event.take().or_else(|| player.take_preview_event());
        event.is_some() && player.current_frame().is_some()
    });
    assert!(matches!(
        event,
        Some(PreviewEvent::ProxyFallback {
            original_stream: 0,
            reason: PreviewFailure::Open(_),
            ..
        })
    ));
    assert_eq!(player.current_frame().unwrap().0.width, 1600);
    assert_eq!(player.position(), Time::from_millis(600));
    let serial = player.current_frame().unwrap().1;
    player.set_preview_source(Some(missing)).unwrap();
    for _ in 0..5 {
        player.update();
    }
    assert_eq!(player.current_frame().unwrap().1, serial);
    assert!(player.take_preview_event().is_none());
    player.set_preview_source(Some(valid)).unwrap();
    assert!(player.current_frame().is_none());
    wait(|| {
        player.update();
        player.current_frame().is_some()
    });
    assert_eq!(player.current_frame().unwrap().0.width, 1280);
    assert_eq!(
        player.current_frame().unwrap().0.pts,
        Time::from_millis(600)
    );
}
