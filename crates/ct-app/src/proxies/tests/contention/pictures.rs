use super::*;

pub fn manager_proxy(fixture: &Fixture, proxy: ct_engine::preview_sources::PreviewProxy) {
    let item = &fixture.project.media[0];
    let mut player = ct_engine::MediaPlayer::open(&item.path, &item.info, None, || {});
    player.set_preview_source(Some(proxy)).unwrap();
    let at = ct_model::Time::from_millis(20);
    player.seek(at);
    let deadline = Instant::now() + WAIT;
    loop {
        assert!(player.update().is_empty());
        assert!(
            player.take_preview_event().is_none(),
            "the generated proxy must play without fallback"
        );
        if player
            .current_frame()
            .is_some_and(|(frame, _)| frame.pts == at)
        {
            break;
        }
        assert!(Instant::now() < deadline, "actual proxy playback picture");
        std::thread::yield_now();
    }
    let mut original = ct_media::VideoDecoder::open(&item.path, Some(0)).unwrap();
    let expected = original.frame_at(at).unwrap().unwrap();
    let (frame, _) = player.current_frame().unwrap();
    assert_eq!((frame.pts, frame.width, frame.height), (at, 64, 48));
    assert_eq!(frame.rgba, expected.rgba);
}

pub fn published(fixture: &Fixture, ready: &crate::media_cache::proxy::Ready) {
    let directory = ready.path.parent().unwrap();
    assert!(directory.join("manifest.json").is_file());
    assert_eq!(
        std::fs::read_dir(directory.parent().unwrap())
            .unwrap()
            .count(),
        1,
        "one successful generation publishes one bundle"
    );
    let at = ct_model::Time::from_millis(20);
    let mut proxy = ct_media::proxy::ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
    let frame = proxy.frame_at(at).unwrap().unwrap();
    let mut source = ct_media::VideoDecoder::open(&fixture.project.media[0].path, Some(0)).unwrap();
    let original = source.frame_at(at).unwrap().unwrap();
    assert_eq!((frame.pts, frame.width, frame.height), (at, 64, 48));
    assert_eq!(frame.rgba, original.rgba);
}
