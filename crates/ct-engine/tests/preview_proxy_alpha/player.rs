use super::fixture::{Fixture, pixel, wait};
use ct_engine::MediaPlayer;
use ct_media::AudioDecoder;
use ct_model::Time;

#[test]
fn alpha_media_proxy_switch_keeps_original_pcm_and_playing_clock() {
    const FRAMES: usize = 2400;
    let fixture = Fixture::new();
    let binding = fixture.proxy();
    let mut reference = AudioDecoder::open(&fixture.source, Some(1), 48_000, 2).unwrap();
    let mut expected = Vec::new();
    while expected.len() < FRAMES * 6 {
        expected.extend(reference.next_chunk().unwrap().unwrap().samples);
    }
    let (output, sink, mut device) = ct_audio::manual_output(48_000);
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
    player.set_preview_source(Some(binding)).unwrap();
    assert!(player.current_frame().is_none());
    wait(|| {
        assert!(player.update().is_empty());
        player.current_frame().is_some()
    });
    let frame = player.current_frame().unwrap().0;
    assert_eq!([frame.width, frame.height], [1280, 720]);
    assert_eq!(pixel(&frame.rgba, frame.width, 100, 100), [0, 0, 0, 0]);
    assert_eq!(pixel(&frame.rgba, frame.width, 400, 100), [60, 20, 10, 64]);
    assert_eq!(pixel(&frame.rgba, frame.width, 800, 100), [32, 96, 64, 128]);
    assert_eq!(player.position(), Time::from_millis(50));
    assert_eq!(device.cleared_at(), cleared);
    assert!(player.is_playing());
    device.pull(&mut actual);
    assert_eq!(actual, expected[FRAMES * 2..FRAMES * 4]);
    player.pause();
    let at = player.position();
    player.set_preview_source(None).unwrap();
    wait(|| {
        assert!(player.update().is_empty());
        player.current_frame().is_some()
    });
    assert_eq!(player.current_frame().unwrap().0.width, 2560);
    assert_eq!(player.position(), at);
    assert_eq!(device.cleared_at(), cleared);
    assert!(!player.is_playing());
    player.play();
    device.pull(&mut actual);
    assert_eq!(actual, expected[FRAMES * 4..FRAMES * 6]);
    assert_eq!(player.position(), Time::from_millis(150));
    assert!(player.take_preview_event().is_none());
}

#[test]
fn changing_alpha_profiles_preserves_pcm_readiness_and_sample_clock_while_playing_and_paused() {
    use ct_media::proxy::Profile;

    // This length is not a multiple of either generated channel's period.
    // An audio restart cannot hide behind repeated identical callback slices.
    const FRAMES: usize = 2401;
    let fixture = Fixture::new();
    let before = std::fs::read(&fixture.source).unwrap();
    let bindings = [
        (Profile::P360, [640, 360]),
        (Profile::P720, [1280, 720]),
        (Profile::P1080, [1920, 1080]),
    ]
    .map(|(profile, size)| (fixture.proxy_with_profile(profile), size));
    let mut reference = AudioDecoder::open(&fixture.source, Some(1), 48_000, 2).unwrap();
    let mut expected = Vec::new();
    while let Some(chunk) = reference.next_chunk().unwrap() {
        expected.extend(chunk.samples);
    }
    assert!(expected.len() >= FRAMES * 2 * 6);
    drop(reference);

    let (output, sink, mut device) = ct_audio::manual_output(48_000);
    let mut player = MediaPlayer::open(&fixture.source, &fixture.info, Some((output, sink)), || {});
    wait(|| {
        assert!(player.update().is_empty());
        player.current_frame().is_some() && device.ready_frames() == device.capacity_frames()
    });
    let cleared = device.cleared_at();
    let mut pulled = 0;
    let mut actual = vec![0.0; FRAMES * 2];
    player.play();
    device.pull(&mut actual);
    assert_eq!(actual, expected[..FRAMES * 2]);
    pulled += FRAMES;

    for (binding, size) in &bindings {
        wait(|| {
            assert!(player.update().is_empty());
            device.ready_frames() == device.capacity_frames()
        });
        let at = Time::from_samples(pulled as i64, 48_000);
        assert_eq!(player.position(), at);
        let buffered = device.ready_frames();
        player.set_preview_source(Some(binding.clone())).unwrap();
        assert!(player.current_frame().is_none());
        assert_eq!(device.ready_frames(), buffered);
        assert_eq!(device.cleared_at(), cleared);
        assert_eq!(player.position(), at);
        assert!(player.is_playing());
        wait(|| {
            assert!(player.update().is_empty());
            player.current_frame().is_some()
        });
        let frame = player.current_frame().unwrap().0;
        assert_eq!([frame.width, frame.height], *size);
        assert_eq!(frame.pts, Time::ZERO);
        for (x, expected_pixel) in [
            (frame.width / 12, [0, 0, 0, 0]),
            (frame.width * 5 / 16, [60, 20, 10, 64]),
            (frame.width * 5 / 8, [32, 96, 64, 128]),
        ] {
            assert_eq!(
                pixel(&frame.rgba, frame.width, x, frame.height / 6),
                expected_pixel
            );
        }
        assert_eq!(player.position(), at);
        assert_eq!(device.ready_frames(), buffered);
        assert_eq!(device.cleared_at(), cleared);
        assert!(player.is_playing());
        assert!(player.take_preview_event().is_none());
        device.pull(&mut actual);
        assert_eq!(actual, expected[pulled * 2..(pulled + FRAMES) * 2]);
        pulled += FRAMES;
        assert_eq!(player.position(), Time::from_samples(pulled as i64, 48_000));
    }

    player.pause();
    wait(|| {
        assert!(player.update().is_empty());
        device.ready_frames() == device.capacity_frames()
    });
    let at = Time::from_samples(pulled as i64, 48_000);
    let buffered = device.ready_frames();
    player
        .set_preview_source(Some(bindings[0].0.clone()))
        .unwrap();
    assert!(player.current_frame().is_none());
    assert_eq!(device.ready_frames(), buffered);
    wait(|| {
        assert!(player.update().is_empty());
        player.current_frame().is_some()
    });
    let frame = player.current_frame().unwrap().0;
    assert_eq!([frame.width, frame.height], [640, 360]);
    assert_eq!(frame.pts, Time::ZERO);
    assert_eq!(player.position(), at);
    assert_eq!(device.ready_frames(), buffered);
    assert_eq!(device.cleared_at(), cleared);
    assert!(!player.is_playing());
    // A paused callback emits silence without consuming queued original PCM.
    device.pull(&mut actual);
    assert!(actual.iter().all(|sample| *sample == 0.0));
    assert_eq!(device.ready_frames(), buffered);
    assert_eq!(player.position(), at);
    player.play();
    device.pull(&mut actual);
    assert_eq!(actual, expected[pulled * 2..(pulled + FRAMES) * 2]);
    pulled += FRAMES;

    wait(|| {
        assert!(player.update().is_empty());
        device.ready_frames() == device.capacity_frames()
    });
    let at = Time::from_samples(pulled as i64, 48_000);
    let buffered = device.ready_frames();
    player.set_preview_source(None).unwrap();
    assert!(player.current_frame().is_none());
    assert_eq!(device.ready_frames(), buffered);
    wait(|| {
        assert!(player.update().is_empty());
        player.current_frame().is_some()
    });
    let frame = player.current_frame().unwrap().0;
    assert_eq!([frame.width, frame.height], [2560, 1440]);
    assert_eq!(frame.pts, Time::from_millis(250));
    assert_eq!(player.position(), at);
    assert_eq!(device.ready_frames(), buffered);
    assert_eq!(device.cleared_at(), cleared);
    assert!(player.is_playing());
    device.pull(&mut actual);
    assert_eq!(actual, expected[pulled * 2..(pulled + FRAMES) * 2]);
    pulled += FRAMES;
    assert_eq!(player.position(), Time::from_samples(pulled as i64, 48_000));
    assert!(player.take_preview_event().is_none());
    assert_eq!(std::fs::read(&fixture.source).unwrap(), before);
    assert_eq!(ct_media::probe(&fixture.source).unwrap(), fixture.info);
}
