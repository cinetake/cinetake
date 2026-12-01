use super::*;
use ct_engine::{
    MediaPlayer,
    preview_sources::{PreviewEvent, PreviewFailure},
};
use std::fs;

fn replace_with_short_video(fixture: &Fixture, path: &std::path::Path) {
    let short = fixture.directory.path().join("short.mkv");
    let mut writer = ct_media::MediaWriter::create(
        &short,
        Some(&ct_media::VideoSettings {
            encoder: "ffv1".into(),
            width: 64,
            height: 48,
            frame_rate: FrameRate::new(100, 1),
            rate: ct_media::RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        }),
        None,
        &[],
    )
    .unwrap();
    writer
        .write_video(&[30, 40, 80, 255].repeat(64 * 48), 64, 48)
        .unwrap();
    writer.finish().unwrap();

    // Keep the manifest's byte length and an openable FFV1 container by filling
    // the unused tail with an EBML Void. The later indexed pictures are missing.
    let mut bytes = fs::read(short).unwrap();
    let full_size = fs::metadata(path).unwrap().len() as usize;
    let padding = full_size.checked_sub(bytes.len() + 9).unwrap();
    bytes.push(0xec);
    bytes.extend_from_slice(&(0x0100_0000_0000_0000 | padding as u64).to_be_bytes());
    bytes.resize(full_size, 0);
    fs::write(path, bytes).unwrap();
}

fn wait_for_frame(player: &mut MediaPlayer, at: Time, mut observe: impl FnMut(PreviewEvent)) {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        player.update();
        while let Some(event) = player.take_preview_event() {
            observe(event);
        }
        if player
            .current_frame()
            .is_some_and(|(frame, _)| frame.pts == at)
        {
            return;
        }
        assert!(Instant::now() < until, "preview did not reach {at:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn playback_rejection_retires_only_the_bad_proxy_and_explicit_generate_repairs_it() {
    let mut fixture = Fixture::new();
    let mut alias = fixture.project.media[0].clone();
    alias.id = MediaId(2);
    fixture.project.media.push(alias);
    fixture.library.reset_for(&fixture.project);
    fixture.settle_library();
    let before = fixture.project.clone();
    let mut manager = Manager::default();
    manager
        .start_with_profile(
            fixture.library.proxy_cache(),
            fixture.request(1),
            Profile::P360,
            Arc::new(|| {}),
        )
        .unwrap();
    fixture.finish(&mut manager, 1);
    let retained_360 = manager.entries[&MediaId(1)].ready[0].clone();

    fixture.generate(&mut manager, 1);
    let old_path = manager.entries[&MediaId(1)].ready[0].path.clone();
    let old = manager.proxy(MediaId(1), 0).unwrap();
    assert_eq!(manager.proxy(MediaId(2), 0), Some(old.clone()));
    replace_with_short_video(&fixture, &old_path);

    let item = &fixture.project.media[0];
    let source = fs::read(&item.path).unwrap();
    let mut player = MediaPlayer::open(&item.path, &item.info, None, || {});
    player.set_preview_source(Some(old.clone())).unwrap();
    wait_for_frame(&mut player, Time::ZERO, |event| {
        panic!("proxy could not open: {event:?}")
    });

    // This explicit Generate starts before rejection is observed. Native cache
    // open passes, so its fresh descriptor still points at the known bad bundle.
    manager
        .start(
            fixture.library.proxy_cache(),
            fixture.request(1),
            Arc::new(|| {}),
        )
        .unwrap();

    let last = Time::from_millis(50);
    // Compare the preview with the actual encoded source. The RGB-to-YUV
    // round trip of the fixture can round a channel by one level.
    let original = ct_media::VideoDecoder::open(&item.path, Some(0))
        .unwrap()
        .frame_at(last)
        .unwrap()
        .unwrap();
    assert!(original.rgba[0].abs_diff(180) <= 2);
    player.seek(last);
    let mut rejected = false;
    wait_for_frame(&mut player, last, |event| {
        let PreviewEvent::ProxyFallback {
            source,
            reason: PreviewFailure::Decode(detail),
            ..
        } = event
        else {
            panic!("expected a late decode failure, got {event:?}");
        };
        assert_eq!(source, old);
        rejected = manager.reject(&source, &detail);
    });
    assert!(rejected);
    assert_eq!(player.current_frame().unwrap().0.rgba[0], original.rgba[0]);

    fixture.finish(&mut manager, 1);
    for id in [MediaId(1), MediaId(2)] {
        assert!(matches!(
            manager.status(id),
            Status::Failed(Failure::Generation(_))
        ));
        assert_eq!(manager.ready_streams(id), 0);
        assert!(!manager.set_enabled(id, true));
    }
    assert!(old_path.is_file(), "the original lease is still held");

    // Selecting the original must not make the same rejected bundle usable
    // again. Generate can retire it without waiting for other readers.
    player.set_preview_source(None).unwrap();
    fixture.generate(&mut manager, 1);
    let fresh = manager.proxy(MediaId(1), 0).unwrap();
    assert_ne!(fresh, old);
    assert_eq!(manager.proxy(MediaId(2), 0), Some(fresh.clone()));
    assert_ne!(manager.entries[&MediaId(1)].ready[0].path, old_path);
    assert!(old_path.parent().unwrap().join("retired").is_file());
    assert!(!manager.reject(&old, "late notification"));
    assert_eq!(manager.proxy(MediaId(1), 0), Some(fresh.clone()));
    player.set_preview_source(Some(fresh)).unwrap();
    wait_for_frame(&mut player, last, |event| {
        panic!("repaired proxy failed: {event:?}")
    });
    assert_eq!(player.current_frame().unwrap().0.rgba[0], original.rgba[0]);
    assert_eq!(fs::read(&fixture.project.media[0].path).unwrap(), source);
    assert_eq!(fixture.project, before);
    assert!(retained_360.path.is_file());
    assert!(!retained_360.path.parent().unwrap().join("retired").exists());
    drop((player, old, retained_360));
    fixture.close(manager);
}
