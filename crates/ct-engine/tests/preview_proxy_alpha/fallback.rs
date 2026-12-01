//! A structurally valid legacy index must not admit transparent stored pictures.
use super::fixture::{Fixture, near, pixel, wait};
use ct_engine::TimelinePlayer;
use ct_engine::preview_sources::{PreviewEvent, PreviewFailure, PreviewProxy, PreviewSources};
use ct_media::proxy::{Limits, ProxyIndex, generate};
use ct_model::{Time, effects::FreezeRegion};
use std::sync::Arc;

#[test]
fn legacy_opaque_index_over_alpha_video_falls_back_as_one_original_pair() {
    let fixture = Fixture::new();
    let path = fixture.path("proxy.mkv");
    let index = generate(
        &fixture.source,
        0,
        &path,
        Limits {
            max_frames: 8,
            max_output_bytes: 32 * 1024 * 1024,
        },
        &|| false,
        |_| {},
    )
    .unwrap();
    let mut bytes = index.encode().unwrap();
    assert_eq!(&bytes[..8], b"CTPXIDX2");
    // Keep native stored data, source identity, size, count and clocks untouched.
    // Only the declared representation changes to the old opaque contract.
    bytes[..8].copy_from_slice(b"CTPXIDX1");
    let opaque = Arc::new(ProxyIndex::decode(&bytes).unwrap());
    let binding = PreviewProxy::new(
        fixture.source.clone(),
        fixture.info.clone(),
        0,
        path,
        opaque,
        Arc::new(()),
    )
    .unwrap();
    let sources = PreviewSources::new(vec![binding.clone()]).unwrap();
    let (mut project, id) = fixture.project();
    project.timeline.tracks[0].clips[0].effects.freeze = Some(FreezeRegion {
        rect: [0.5, 0.0, 0.25, 0.5],
        frame: Time::from_millis(250),
        ..Default::default()
    });
    let before = serde_json::to_vec(&project).unwrap();
    let project = Arc::new(project);
    let mut player = TimelinePlayer::new(project.clone(), None, || {});
    player.set_max_frame_size(Some((2560, 1440)));
    player.set_preview_sources(sources.clone());
    player.seek(Time::from_millis(750));
    let mut event = None;
    wait(|| {
        player.update();
        event = event.take().or_else(|| player.take_preview_event());
        player.frames_ready()
    });
    assert!(
        matches!(event,
        Some(PreviewEvent::ProxyFallback { source, reason: PreviewFailure::Decode(_), .. })
            if source == binding),
        "opaque contract rejection must reach the real player fallback"
    );
    let frame = player.frame(id).unwrap();
    assert_eq!([frame.width, frame.height], [2560, 1440]);
    assert_eq!(player.frame_time(id), Some(Time::from_millis(750)));
    near(pixel(&frame.rgba, frame.width, 200, 200), [0, 0, 0, 0], 0);
    near(
        pixel(&frame.rgba, frame.width, 800, 200),
        [60, 20, 10, 64],
        0,
    );
    near(
        pixel(&frame.rgba, frame.width, 1600, 200),
        [48, 80, 112, 128],
        0,
    );
    near(
        pixel(&frame.rgba, frame.width, 1600, 1200),
        [96, 32, 80, 128],
        0,
    );
    assert!(
        player.take_preview_event().is_none(),
        "one representation failure"
    );
    player.set_preview_sources(sources);
    player.update();
    assert!(
        player.frames_ready(),
        "same failed descriptor must not restart native work"
    );
    assert_eq!(player.frame(id).unwrap().width, 2560);
    assert!(player.take_preview_event().is_none());
    assert_eq!(player.position(), Time::from_millis(750));
    assert!(!player.is_playing());
    assert_eq!(serde_json::to_vec(&*project).unwrap(), before);
}
