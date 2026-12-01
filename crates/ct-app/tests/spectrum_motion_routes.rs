//! Actual local-track spectrum inside a transform-exposed Group.
#[path = "spectrum_motion_routes/delivery.rs"]
mod delivery;
#[path = "spectrum_motion_routes/fixture.rs"]
mod fixture;

use ct_app::composition_levels::{CompositionLevels, Scope, Status};
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::export::render_frame;
use ct_engine::scene_cache::SceneCache;
use ct_model::annotation::SpectrumBandCount;
use ct_model::{Project, Time};
use ct_render::{Compositor, GpuContext, RenderTarget};
use fixture::*;

fn preview(
    levels: &mut CompositionLevels,
    ctx: &egui::Context,
    project: &Project,
    at: Time,
    gpu: &GpuContext,
    cache: &mut SceneCache,
) -> (Vec<u8>, Status) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        levels.begin_frame();
        let stamp = levels.stamp();
        let (scene, status) = levels.draw(ctx, project, Some(stamp), false, |frame| {
            build_scene_with_options(
                project,
                at,
                1.0,
                cache,
                |_| None,
                SceneOptions {
                    audio_frame: frame,
                    ..Default::default()
                },
            )
        });
        levels.end_frame();
        match status {
            Status::ReadySpectrum {
                spectrum: Some(_), ..
            } => {
                let target = RenderTarget::new(&gpu.device, SIZE);
                Compositor::new(&gpu.device, &gpu.queue).render(&scene, &target);
                return (target.read_rgba(&gpu.device, &gpu.queue), status);
            }
            Status::Pending if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            other => panic!("generated local spectrum did not become ready: {other:?}"),
        }
    }
}

#[test]
fn grouped_spectrum_band_styles_reuse_actual_analysis_and_render_current_exposure() {
    let fixture = Fixture::new();
    let source_bytes = std::fs::read(&fixture.path).unwrap();
    let mut project = fixture.project(SpectrumBandCount::ThirtyTwo);
    let original = project.clone();
    let ctx = egui::Context::default();
    let gpu = ct_render::headless_device().unwrap();
    let mut levels = CompositionLevels::new(&ctx);
    let scope = Scope {
        document: 77,
        epoch: 2,
        path: vec![],
    };
    levels.sync(&project, scope.clone(), 1);
    let stamp = levels.stamp();
    let mut cache = SceneCache::new();
    let (_, signal) = preview(&mut levels, &ctx, &project, ms(1000), &gpu, &mut cache);
    let mut images = Vec::new();
    for (index, bands) in SpectrumBandCount::ALL.into_iter().enumerate() {
        set_bands(&mut project, bands);
        let before = project.clone();
        levels.sync(&project, scope.clone(), index as u64 + 2);
        assert_eq!(
            levels.stamp(),
            stamp,
            "band geometry preserves the accepted audio owner"
        );
        let (actual, observed) = preview(&mut levels, &ctx, &project, ms(1000), &gpu, &mut cache);
        assert_eq!(
            observed, signal,
            "same source/clock retains exact canonical analysis"
        );
        assert_row(&actual, bands, 0, true);
        let offline = render_frame(&project, ms(1000), SIZE, Some(&gpu)).unwrap();
        assert_eq!(actual, offline, "actual scoped preview/offline parity");
        let later = render_frame(&project, ms(1050), SIZE, Some(&gpu)).unwrap();
        assert_row(&later, bands, 2, true);
        let mut plain = project.clone();
        plain.timeline.tracks[0].clips[0].effects.motion_blur = None;
        assert_row(
            &render_frame(&plain, ms(1000), SIZE, Some(&gpu)).unwrap(),
            bands,
            0,
            false,
        );
        assert_eq!(
            project, before,
            "draw and offline routes preserve model bytes"
        );
        images.push(actual);
    }
    assert!(
        images.windows(2).all(|pair| pair[0] != pair[1]),
        "new style reaches raster cache"
    );
    assert!(ct_engine::audio_levels::scopes::compatible(
        &original, &project
    ));
    // A real local audio change is an independently positive invalidation control.
    let ct_model::ClipSource::Group(group) = &mut project.timeline.tracks[0].clips[0].source else {
        panic!("Group");
    };
    group.timeline.tracks[0].muted = true;
    levels.sync(&project, scope, 100);
    assert_ne!(levels.stamp(), stamp);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), source_bytes);
}
