//! Two real draw callers share one deferred demand without sharing source pixels.
use super::*;
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::scene_cache::SceneCache;
use ct_model::annotation::AudioVisualizerSource as Binding;
use ct_render::{ImageData, LayerContent, Scene};

fn project(fixture: &support::Fixture) -> (Project, [ClipId; 2]) {
    let mut project = fixture.project();
    let source = project.timeline.tracks[0].clips[0].source.clone();
    project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                source,
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    project.timeline.tracks[1].volume = 0.25;
    let ids = std::array::from_fn(|index| {
        let track = project.timeline.tracks[index].id;
        let mut annotation = Annotation::audio_level_bars();
        annotation.audio_source = Binding::TrackPreMaster(track);
        annotation.size = [128.0, 100.0];
        let row = project.timeline.tracks.len();
        project.timeline.add_track(row);
        let (start, duration) = if index == 0 {
            (Time::ZERO, Time::from_millis(500))
        } else {
            (Time::from_millis(500), Time::from_millis(1500))
        };
        project
            .timeline
            .insert_clip(
                row,
                Clip::new(
                    start,
                    duration,
                    ClipSource::Annotation(Box::new(annotation)),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap()
    });
    project.timeline.validate().unwrap();
    (project, ids)
}

fn images(scene: &Scene) -> Vec<ImageData> {
    let mut found = Vec::new();
    for layer in &scene.layers {
        match &layer.content {
            LayerContent::PremultipliedImage(image) => found.push(image.clone()),
            LayerContent::Composition(child) => found.extend(images(child)),
            _ => {}
        }
    }
    found
}

fn draw(
    owner: &mut Running,
    ctx: &egui::Context,
    project: &Project,
    at: Time,
    stamp: Option<Stamp>,
    cache: &mut SceneCache,
) -> (Vec<ImageData>, Status) {
    owner.0.draw(ctx, project, stamp, false, |audio_frame| {
        images(&build_scene_with_options(
            project,
            at,
            1.0,
            cache,
            |_| None,
            SceneOptions {
                audio_frame,
                ..Default::default()
            },
        ))
    })
}

fn expect(image: &ImageData, project: &Project, id: ClipId, peak: [f32; 2]) {
    let ClipSource::Annotation(annotation) = &project.timeline.clip(id).unwrap().source else {
        panic!("fixture remains an annotation");
    };
    let mut flat = annotation.as_ref().clone();
    flat.audio_source = Binding::Composition;
    let expected = ct_draw::rasterize_at_with_levels(&flat, 1.0, Time::ZERO, Some(peak)).unwrap();
    assert!(
        expected
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] != 0)
            .count()
            > 100,
        "the independent known binary peak produces a visible reference"
    );
    assert_eq!(
        [image.width, image.height],
        [expected.width, expected.height]
    );
    assert!(
        image.rgba.as_ref() == &expected.rgba,
        "scoped preview raster must follow the selected source and current style"
    );
}

fn ready_pair(
    owner: &mut Running,
    project: &Project,
    caches: &mut [SceneCache; 2],
) -> [ImageData; 2] {
    let ctx = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        owner.0.begin_frame();
        let first = draw(
            owner,
            &ctx,
            project,
            Time::from_millis(100),
            None,
            &mut caches[0],
        );
        let second = draw(
            owner,
            &ctx,
            project,
            Time::from_millis(1000),
            None,
            &mut caches[1],
        );
        owner.0.end_frame();
        assert!(
            !matches!(first.1, Status::Failed(_) | Status::Stale),
            "{:?}",
            first.1
        );
        assert!(
            !matches!(second.1, Status::Failed(_) | Status::Stale),
            "{:?}",
            second.1
        );
        if first.0.len() == 1 && second.0.len() == 1 {
            return [first.0[0].clone(), second.0[0].clone()];
        }
        assert!(
            Instant::now() < deadline,
            "both view demands must survive one complete pass"
        );
        std::thread::yield_now();
    }
}

#[test]
fn two_draw_callers_keep_both_sources_and_their_exact_times() {
    let fixture = support::Fixture::new(2);
    let (project, ids) = project(&fixture);
    let mut owner = Running::new(&project);
    let mut caches = [SceneCache::new(), SceneCache::new()];
    let got = ready_pair(&mut owner, &project, &mut caches);
    expect(&got[0], &project, ids[0], [0.125, 0.03125]);
    expect(&got[1], &project, ids[1], [0.015625, 0.00390625]);
    assert!(got[0].rgba != got[1].rgba, "two local sources do not alias");
}

#[test]
fn compatible_style_updates_raster_pixels_without_replacing_audio_and_stale_candidate_stays_blank()
{
    let fixture = support::Fixture::new(2);
    let (mut project, ids) = project(&fixture);
    let mut owner = Running::new(&project);
    let mut caches = [SceneCache::new(), SceneCache::new()];
    let before = ready_pair(&mut owner, &project, &mut caches);
    let accepted = owner.0.stamp();
    let at = project.timeline.find(ids[0]).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut project.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!()
    };
    annotation.style.fill = Some([20, 220, 100, 255]);
    owner.0.sync(&project, scope(), 2);
    assert_eq!(
        owner.0.stamp(),
        accepted,
        "pure style retains accepted audio owner"
    );
    let after = ready_pair(&mut owner, &project, &mut caches);
    expect(&after[0], &project, ids[0], [0.125, 0.03125]);
    assert!(
        after[0].rgba != before[0].rgba,
        "the retained owner must not freeze old style"
    );
    assert!(
        after[1].rgba == before[1].rgba,
        "unmodified source raster remains identical"
    );

    let candidate = project.clone();
    project.timeline.tracks[0].volume = 0.5;
    owner.0.sync(&project, scope(), 3);
    assert_ne!(owner.0.stamp(), accepted);
    owner.0.begin_frame();
    let (old, status) = draw(
        &mut owner,
        &egui::Context::default(),
        &candidate,
        Time::from_millis(100),
        Some(accepted),
        &mut caches[0],
    );
    assert_eq!(status, Status::Stale);
    assert!(
        old.is_empty(),
        "a stale captured candidate cannot borrow the old cached image"
    );
    owner.0.end_frame();
}

#[test]
fn explicit_refresh_rejects_old_draw_stamp_even_when_project_values_are_equal() {
    let fixture = support::Fixture::new(2);
    let (project, _) = project(&fixture);
    let mut owner = Running::new(&project);
    let mut caches = [SceneCache::new(), SceneCache::new()];
    let _ = ready_pair(&mut owner, &project, &mut caches);
    let captured = owner.0.stamp();
    let candidate = project.clone();

    // Refresh means potentially changed same-path source bytes. Equal serialized
    // values and a compatible AudioFrame are insufficient to authorize old stamps.
    owner.0.refresh();
    assert_ne!(owner.0.stamp(), captured);
    assert_eq!(candidate, project);
    owner.0.begin_frame();
    let (old, status) = draw(
        &mut owner,
        &egui::Context::default(),
        &candidate,
        Time::from_millis(100),
        Some(captured),
        &mut caches[0],
    );
    assert_eq!(status, Status::Stale);
    assert!(
        old.is_empty(),
        "an old stamp cannot use a same-value refreshed owner"
    );
    owner.0.end_frame();
}
