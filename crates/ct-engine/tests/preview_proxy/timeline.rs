use super::fixture::{Fixture, wait};
use super::project::FixtureProject;
use ct_engine::TimelinePlayer;
use ct_engine::export::ExportFrames;
use ct_engine::preview_sources::PreviewSources;
use ct_media::VideoDecoder;
use ct_model::effects::FreezeRegion;
use ct_model::{Speed, Time};
use std::sync::Arc;

#[test]
fn timeline_proxy_keeps_original_source_time_paired_freeze_and_original_export() {
    let fixture = Fixture::new();
    let (binding, _) = fixture.proxy(0);
    let (mut project, id) = fixture.project(0);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source_in = Time::from_millis(100);
    clip.duration = Time::from_millis(500);
    clip.speed = Speed::from_factor(2.0);
    clip.effects.freeze = Some(FreezeRegion {
        rect: [0.0, 0.0, 0.5, 1.0],
        frame: Time::from_millis(200),
        ..Default::default()
    });
    project.timeline.validate().unwrap();
    let original = Arc::new(project);
    let before = serde_json::to_vec(&*original).unwrap();
    let mut player = TimelinePlayer::new(original.clone(), None, || {});
    player.set_max_frame_size(Some((1600, 1000)));
    player.set_preview_sources(PreviewSources::new(vec![binding]).unwrap());
    let mut reference = VideoDecoder::open(&fixture.source, Some(0)).unwrap();
    let frozen = reference
        .frame_at(Time::from_millis(200))
        .unwrap()
        .unwrap()
        .pixel(20, 20);
    let mut exports = ExportFrames::new((1600, 1000));
    for (timeline_ms, source_ms) in [(300, 700), (50, 200), (400, 900)] {
        let at = Time::from_millis(timeline_ms);
        let expected = reference
            .frame_at(Time::from_millis(source_ms))
            .unwrap()
            .unwrap();
        player.seek(at);
        wait(|| {
            player.update();
            player.frames_ready()
        });
        let preview = player.frame(id).unwrap();
        assert_eq!(
            [preview.width, preview.height],
            [1280, 720],
            "actual proxy raster"
        );
        assert_eq!(
            player.frame_time(id),
            Some(expected.pts),
            "storage clock must not escape"
        );
        let pixel = |x, y| {
            let i = ((y * preview.width + x) * 4) as usize;
            &preview.rgba[i..i + 4]
        };
        assert_eq!(pixel(300, 360), frozen, "paired frozen frame at proxy size");
        assert_eq!(pixel(900, 360), expected.pixel(1200, 450));
        let exported = exports.frame(&original, id, at).unwrap();
        assert_eq!(
            [exported.width, exported.height],
            [1600, 900],
            "export keeps original detail"
        );
        let i = ((450 * exported.width + 400) * 4) as usize;
        assert_eq!(&exported.rgba[i..i + 4], frozen);
        assert_eq!(player.position(), at);
        assert!(!player.is_playing());
        assert!(Arc::ptr_eq(player.project(), &original));
    }
    let at = player.position();
    player.set_preview_sources(PreviewSources::default());
    assert!(
        player.frame(id).is_none(),
        "retired source frame is not reused"
    );
    wait(|| {
        player.update();
        player.frames_ready()
    });
    assert_eq!(player.frame(id).unwrap().width, 1600);
    assert_eq!(player.position(), at);
    assert!(player.take_preview_event().is_none());
    assert_eq!(serde_json::to_vec(&*original).unwrap(), before);
}

#[test]
fn selected_camera_proxy_uses_original_nonconsecutive_stream_identity() {
    let fixture = Fixture::new();
    let (screen, _) = fixture.proxy(0);
    let (camera, _) = fixture.proxy(2);
    let (project, id) = fixture.project(2);
    let mut player = TimelinePlayer::new(Arc::new(project), None, || {});
    player.set_preview_sources(PreviewSources::new(vec![screen, camera]).unwrap());
    player.seek(Time::from_millis(700));
    wait(|| {
        player.update();
        player.frames_ready()
    });
    let frame = player.frame(id).unwrap();
    assert_eq!([frame.width, frame.height], [1080, 720]);
    let mut reference = VideoDecoder::open(&fixture.source, Some(2)).unwrap();
    let expected = reference.frame_at(Time::from_millis(700)).unwrap().unwrap();
    assert_eq!(player.frame_time(id), Some(expected.pts));
    assert_eq!(&frame.rgba[..4], expected.pixel(0, 0));
}

#[test]
fn nested_trim_speed_and_held_group_share_the_original_camera_clock() {
    use ct_engine::composition::build_scene;
    use ct_engine::scene_cache::SceneCache;
    use ct_model::{Clip, ClipSource, Group};

    let fixture = Fixture::new();
    let (camera, _) = fixture.proxy(2);
    let (mut project, _) = fixture.project(2);
    // Timeline::default has no tracks; a new Project owns the editable defaults.
    let child = std::mem::replace(&mut project.timeline, ct_model::Project::default().timeline);
    let mut group = Clip::new(
        Time::from_millis(1000),
        Time::from_millis(300),
        ClipSource::Group(Box::new(Group::new(child))),
        Time::from_millis(200),
        Some(Time::from_millis(1100)),
    );
    group.speed = Speed::from_factor(2.0);
    let group_id = project.timeline.insert_clip(0, group).unwrap();
    project.timeline.validate().unwrap();
    let mut player = TimelinePlayer::new(Arc::new(project.clone()), None, || {});
    player.set_preview_sources(PreviewSources::new(vec![camera]).unwrap());
    for (outer_ms, original_ms) in [(1250, 700), (1100, 400)] {
        let at = Time::from_millis(outer_ms);
        player.seek(at);
        wait(|| {
            player.update();
            player.frames_ready()
        });
        let mut selected = None;
        let _ = build_scene(&project, at, 1.0, &mut SceneCache::new(), |id| {
            selected = Some(id);
            player.frame(id)
        });
        let id = selected.expect("actual nested media request");
        assert_eq!(player.frame(id).unwrap().width, 1080);
        assert_eq!(player.frame_time(id), Some(Time::from_millis(original_ms)));
    }
    let location = project.timeline.find(group_id).unwrap();
    project.timeline.tracks[location.track].clips[location.index].speed = Speed::STILL;
    project.timeline.validate().unwrap();
    player.set_project(Arc::new(project.clone()));
    let at = Time::from_millis(1250);
    player.seek(at);
    wait(|| {
        player.update();
        player.frames_ready()
    });
    let mut selected = None;
    let _ = build_scene(&project, at, 1.0, &mut SceneCache::new(), |id| {
        selected = Some(id);
        player.frame(id)
    });
    let id = selected.unwrap();
    assert_eq!(player.frame(id).unwrap().width, 1080);
    assert_eq!(player.frame_time(id), Some(Time::from_millis(200)));
}

#[test]
fn timeline_failure_retires_every_matching_clip_and_reload_returns_to_originals() {
    use ct_engine::preview_sources::{PreviewEvent, PreviewFailure};

    let fixture = Fixture::new();
    let (valid, index) = fixture.proxy(0);
    let failed = fixture.binding(0, fixture.path("missing.mkv"), index, Arc::new(()));
    let sources = PreviewSources::new(vec![failed.clone()]).unwrap();
    let (mut project, first) = fixture.project(0);
    let second_clip = project.timeline.tracks[0].clips[0].clone();
    let second = project.timeline.insert_clip(1, second_clip).unwrap();
    let project = Arc::new(project);
    let mut player = TimelinePlayer::new(project.clone(), None, || {});
    player.set_preview_sources(sources.clone());
    player.seek(Time::from_millis(600));
    let mut event = None;
    wait(|| {
        player.update();
        event = event.take().or_else(|| player.take_preview_event());
        event.is_some() && player.frames_ready()
    });
    assert!(
        matches!(event, Some(PreviewEvent::ProxyFallback { source, reason: PreviewFailure::Open(_), .. }) if source == failed)
    );
    for id in [first, second] {
        assert_eq!(player.frame(id).unwrap().width, 1600);
    }
    assert!(
        player.take_preview_event().is_none(),
        "one shared representation failure"
    );
    player.set_preview_sources(sources);
    player.update();
    assert!(
        player.frames_ready(),
        "same descriptor must not restart a failed proxy"
    );
    assert!(player.take_preview_event().is_none());
    player.set_preview_sources(PreviewSources::new(vec![valid]).unwrap());
    for id in [first, second] {
        assert!(player.frame(id).is_none());
    }
    wait(|| {
        player.update();
        player.frames_ready()
    });
    for id in [first, second] {
        assert_eq!(player.frame(id).unwrap().width, 1280);
    }
    player.reload_sources(project);
    for id in [first, second] {
        assert!(player.frame(id).is_none());
    }
    wait(|| {
        player.update();
        player.frames_ready()
    });
    for id in [first, second] {
        assert_eq!(player.frame(id).unwrap().width, 1600);
    }
    assert_eq!(player.position(), Time::from_millis(600));
}
