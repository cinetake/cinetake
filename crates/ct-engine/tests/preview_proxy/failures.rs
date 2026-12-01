use super::PreviewProxy;
use super::fixture::{Fixture, wait};
use super::project::FixtureProject;
use ct_engine::preview_sources::{PreviewEvent, PreviewFailure, PreviewSources};
use ct_engine::{MediaPlayer, TimelinePlayer};
use ct_media::VideoDecoder;
use ct_media::proxy::ProxyIndex;
use ct_model::Time;
use ct_model::effects::FreezeRegion;
use std::sync::Arc;

/// The structural index is valid and the video length is unchanged, but the last
/// declared ordinal has no corresponding picture. No open bundle is rewritten.
fn extra_ordinal(fixture: &Fixture) -> (PreviewProxy, Time) {
    let (_, index) = fixture.proxy(0);
    let missing = *index.timestamps().last().unwrap() + Time::from_millis(50);
    assert!(missing < fixture.info.duration);
    let mut encoded = index.encode().unwrap();
    assert_eq!(&encoded[..8], b"CTPXIDX1");
    encoded[44..48].copy_from_slice(&((index.frame_count() + 1) as u32).to_le_bytes());
    encoded.extend_from_slice(&missing.ticks().to_le_bytes());
    let broken = Arc::new(ProxyIndex::decode(&encoded).unwrap());
    assert_eq!(broken.video_bytes(), index.video_bytes());
    assert_eq!(broken.frame_count(), index.frame_count() + 1);
    assert_eq!(
        broken.timestamps()[..index.frame_count()],
        *index.timestamps()
    );
    (
        fixture.binding(0, fixture.path("proxy-0.mkv"), broken, Arc::new(())),
        missing,
    )
}

#[test]
fn missing_stored_ordinal_reports_decode_and_reopens_the_whole_original() {
    let fixture = Fixture::new();
    let (broken, missing) = extra_ordinal(&fixture);
    let mut reference = VideoDecoder::open(&fixture.source, Some(0)).unwrap();
    let expected = reference.frame_at(missing).unwrap().unwrap();
    let mut media = MediaPlayer::open(&fixture.source, &fixture.info, None, || {});
    media.set_preview_source(Some(broken.clone())).unwrap();
    media.seek(missing);
    let mut event = None;
    wait(|| {
        media.update();
        event = event.take().or_else(|| media.take_preview_event());
        event.is_some() && media.current_frame().is_some()
    });
    assert!(matches!(event, Some(PreviewEvent::ProxyFallback {
        source, reason: PreviewFailure::Decode(_), ..
    }) if source == broken));
    let frame = media.current_frame().unwrap().0;
    assert_eq!([frame.width, frame.height], [1600, 900]);
    assert_eq!(frame.pts, expected.pts);
    assert_eq!(frame.pixel(1200, 450), expected.pixel(1200, 450));
    assert_eq!(media.position(), missing);
    assert!(!media.is_playing());
    assert!(media.take_preview_event().is_none());
    drop(media);

    let (mut project, first) = fixture.project(0);
    project.timeline.tracks[0].clips[0].duration = fixture.info.duration;
    let sibling = project.timeline.tracks[0].clips[0].clone();
    let second = project.timeline.insert_clip(1, sibling).unwrap();
    project.timeline.validate().unwrap();
    let mut player = TimelinePlayer::new(Arc::new(project), None, || {});
    player.set_preview_sources(PreviewSources::new(vec![broken.clone()]).unwrap());
    player.seek(missing);
    let mut event = None;
    wait(|| {
        player.update();
        event = event.take().or_else(|| player.take_preview_event());
        event.is_some() && player.frames_ready()
    });
    assert!(matches!(event, Some(PreviewEvent::ProxyFallback {
        source, reason: PreviewFailure::Decode(_), ..
    }) if source == broken));
    for id in [first, second] {
        let frame = player.frame(id).unwrap();
        assert_eq!([frame.width, frame.height], [1600, 900]);
        assert_eq!(player.frame_time(id), Some(expected.pts));
        let offset = ((450 * frame.width + 1200) * 4) as usize;
        assert_eq!(&frame.rgba[offset..offset + 4], expected.pixel(1200, 450));
    }
    assert_eq!(player.position(), missing);
    assert!(player.take_preview_event().is_none(), "one shared failure");
}

#[test]
fn missing_proxy_freeze_ordinal_falls_back_as_one_original_representation() {
    let fixture = Fixture::new();
    let (broken, missing) = extra_ordinal(&fixture);
    let at = Time::from_millis(600);
    let (mut project, id) = fixture.project(0);
    project.timeline.tracks[0].clips[0].effects.freeze = Some(FreezeRegion {
        rect: [0.0, 0.0, 0.5, 1.0],
        frame: missing,
        ..Default::default()
    });
    project.timeline.validate().unwrap();
    let mut reference = VideoDecoder::open(&fixture.source, Some(0)).unwrap();
    let frozen = reference
        .frame_at(missing)
        .unwrap()
        .unwrap()
        .pixel(400, 450);
    let live = reference.frame_at(at).unwrap().unwrap().pixel(1200, 450);
    assert_ne!(
        frozen, live,
        "different source times discriminate both halves"
    );
    let mut player = TimelinePlayer::new(Arc::new(project), None, || {});
    let sources = PreviewSources::new(vec![broken.clone()]).unwrap();
    player.set_preview_sources(sources.clone());
    player.seek(at);
    let mut event = None;
    wait(|| {
        player.update();
        event = event.take().or_else(|| player.take_preview_event());
        event.is_some() && player.frames_ready()
    });
    assert!(matches!(event, Some(PreviewEvent::ProxyFallback {
        source, reason: PreviewFailure::Freeze(_), ..
    }) if source == broken));
    let frame = player.frame(id).unwrap();
    assert_eq!([frame.width, frame.height], [1600, 900]);
    let pixel = |x, y| {
        let offset = ((y * frame.width + x) * 4) as usize;
        &frame.rgba[offset..offset + 4]
    };
    assert_eq!(pixel(400, 450), frozen, "frozen half uses original picture");
    assert_eq!(
        pixel(1200, 450),
        live,
        "live half also uses original picture"
    );
    assert_eq!(player.frame_time(id), Some(at));
    assert_eq!(player.position(), at);
    assert!(!player.is_playing());
    player.set_preview_sources(sources);
    player.update();
    assert!(
        player.frames_ready(),
        "repeated descriptor must remain quarantined"
    );
    assert!(player.take_preview_event().is_none());
}
