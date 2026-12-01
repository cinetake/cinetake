//! Missing-spectrum semantics, hidden matte traversal and a real late DSP error.
use super::same;
use ct_engine::audio_levels::scopes::{ScopeLimits, ScopeManifest, SourceKey};
use ct_engine::audio_levels::{
    AudioFrame, LevelError, SpectrumBands, SpectrumSnapshot, StereoEnvelope, VisualRequest,
    VisualSignals,
};
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::export::{ExportError, export, render_frame};
use ct_engine::scene_cache::SceneCache;
use ct_model::annotation::AudioVisualizerSource as Binding;
use ct_model::matte::{Matte, MatteMode, MatteSource};
use ct_model::{Annotation, Clip, ClipSource, Group, Project, Speed, Time, Timeline};
use ct_render::{Compositor, GpuContext, LayerContent, RenderTarget, Scene};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[allow(dead_code)]
#[path = "../audio_levels_integration/support.rs"]
mod audio;
use super::output;

fn visual(annotation: Annotation) -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(2.0),
        ClipSource::Annotation(Box::new(annotation)),
        Time::ZERO,
        None,
    )
}

fn pixels(scene: &Scene, gpu: &GpuContext) -> Vec<u8> {
    let target = RenderTarget::new(&gpu.device, scene.size);
    Compositor::new(&gpu.device, &gpu.queue).render(scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}

fn images(scene: &Scene) -> usize {
    scene
        .layers
        .iter()
        .map(|layer| match &layer.content {
            LayerContent::PremultipliedImage(_) => 1,
            LayerContent::Composition(child) => images(child),
            _ => 0,
        })
        .sum()
}

#[test]
fn known_spectrum_warmup_never_borrows_legacy_or_previous_spectrum_pixels() {
    let mut project = Project::default();
    project.settings.canvas = [160, 120];
    let mut annotation = Annotation::audio_spectrum();
    annotation.size = [144.0, 100.0];
    annotation.audio_source = Binding::TrackPreMaster(project.timeline.tracks[0].id);
    project.timeline.insert_clip(1, visual(annotation)).unwrap();
    let manifest = ScopeManifest::new(Arc::new(project.clone()), ScopeLimits::default()).unwrap();
    let complete = Cell::new(false);
    let calls = Cell::new(0);
    let lookup = |request: VisualRequest<'_>| {
        calls.set(calls.get() + 1);
        let source = request.source.unwrap();
        assert_eq!(source.completed_buckets(), 3);
        Some(VisualSignals::spectrum(&SpectrumSnapshot {
            window: [StereoEnvelope::default(); 100],
            bands: complete.get().then_some(SpectrumBands([[u16::MAX; 32]; 2])),
        }))
    };
    let frame = AudioFrame::new(&manifest, &project, &lookup).unwrap();
    let legacy = [[1.0; 32]; 2];
    let mut cache = SceneCache::new();
    for (ready, expected) in [(false, 0), (true, 1), (false, 0)] {
        complete.set(ready);
        let scene = build_scene_with_options(
            &project,
            Time::from_millis(30),
            1.0,
            &mut cache,
            |_| None,
            SceneOptions {
                audio_frame: Some(&frame),
                audio_spectrum: Some(&legacy),
                ..Default::default()
            },
        );
        assert_eq!(
            images(&scene),
            expected,
            "None is authoritative within a ready scoped snapshot"
        );
    }
    assert_eq!(calls.get(), 3);
}

#[test]
fn hidden_local_visualizer_matte_uses_its_group_clock_in_preview_and_frame_export() {
    let input = audio::Fixture::new(2);
    let path = input.project().media[0].path.clone();
    let mut local = input.project();
    local.settings.canvas = [160, 120];
    local.settings.background = [0, 0, 0, 255];
    local.timeline.tracks[0].volume = 0.5;
    while local.timeline.tracks.len() < 3 {
        local.timeline.add_track(local.timeline.tracks.len());
    }
    let mut mask = Annotation::audio_level_bars();
    mask.size = [96.0, 96.0];
    mask.style.fill = Some([255; 4]);
    mask.audio_source = Binding::TrackPreMaster(local.timeline.tracks[0].id);
    let mask_id = local.timeline.insert_clip(2, visual(mask)).unwrap();
    local.timeline.tracks[2].hidden = true;
    let mut green = Clip::new(
        Time::ZERO,
        Time::from_seconds(2.0),
        ClipSource::Color([24, 210, 84, 255]),
        Time::ZERO,
        None,
    );
    green.effects.matte = Some(Matte {
        source: MatteSource::Track(local.timeline.tracks[2].id),
        mode: MatteMode::Alpha,
    });
    local.timeline.insert_clip(1, green).unwrap();
    let mut project = local.clone();
    project.timeline = Timeline::with_tracks(2);
    let mut wrapper = Clip::new(
        Time::from_millis(200),
        Time::from_seconds(2.0),
        ClipSource::Group(Box::new(Group::new(local.timeline.clone()))),
        Time::from_millis(300),
        Some(Time::from_seconds(2.0)),
    );
    wrapper.speed = Speed::from_factor(0.5);
    wrapper.audio.volume.value = 0.125;
    let group = project.timeline.insert_clip(0, wrapper).unwrap();
    project.timeline.validate().unwrap();
    let at = Time::from_seconds(1.0);
    let local_at = Time::from_millis(700); // .3 + (1 - .2) / 2
    let peak = [0.4375, 0.21875]; // generated loud section times local gain .5
    let mut reference = local.clone();
    let ClipSource::Annotation(mask) = &mut reference.timeline.tracks[2].clips[0].source else {
        unreachable!()
    };
    mask.audio_source = Binding::Composition;
    let mut cache = SceneCache::new();
    let reference_scene = build_scene_with_options(
        &reference,
        local_at,
        1.0,
        &mut cache,
        |_| None,
        SceneOptions {
            audio_levels: Some(peak),
            ..Default::default()
        },
    );
    let gpu = ct_render::headless_device().unwrap();
    let expected = pixels(&reference_scene, &gpu);
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[1] > 150 && pixel[0] < 40)
            .count()
            > 100,
        "the generated bars must expose real green picture through the hidden matte"
    );
    let manifest = ScopeManifest::new(Arc::new(project.clone()), ScopeLimits::default()).unwrap();
    let calls = Cell::new(0);
    let lookup = |request: VisualRequest<'_>| {
        calls.set(calls.get() + 1);
        assert_eq!(request.path, [group]);
        assert_eq!(request.clip, mask_id);
        assert_eq!(request.outer, at);
        let source = request.source.unwrap();
        assert_eq!(source.time(), local_at);
        assert_eq!(
            source.source().key,
            SourceKey::LocalTrack {
                scope: vec![group],
                track: local.timeline.tracks[0].id
            }
        );
        Some(VisualSignals::peak(ct_engine::audio_levels::StereoPeak(
            peak,
        )))
    };
    let frame = AudioFrame::new(&manifest, &project, &lookup).unwrap();
    let scene = build_scene_with_options(
        &project,
        at,
        1.0,
        &mut cache,
        |_| None,
        SceneOptions {
            audio_frame: Some(&frame),
            audio_levels: Some([1.0; 2]),
            ..Default::default()
        },
    );
    assert_eq!(
        calls.get(),
        1,
        "hidden-but-required matte is a real audio consumer"
    );
    same(&pixels(&scene, &gpu), &expected, "hidden matte preview");
    same(
        &render_frame(&project, at, [160, 120], Some(&gpu)).unwrap(),
        &expected,
        "hidden matte actual export",
    );
    drop(input);
    assert!(!path.exists());
    assert!(!path.parent().unwrap().exists());
}

#[test]
fn later_nonfinite_local_bus_error_never_publishes_the_successful_export_prefix() {
    let input = audio::Fixture::new(2);
    let path = input.project().media[0].path.clone();
    let mut project = input.project();
    project.settings.canvas = [160, 120];
    project.timeline.tracks[0].volume = f32::MAX;
    project.timeline.tracks[0].clips[0].audio.volume.value = 2.0;
    let mut bars = Annotation::audio_level_bars();
    bars.size = [96.0, 96.0];
    bars.style.fill = Some([255; 4]);
    bars.audio_source = Binding::TrackPreMaster(project.timeline.tracks[0].id);
    project.timeline.insert_clip(1, visual(bars)).unwrap();
    let gpu = ct_render::headless_device().unwrap();
    let first = render_frame(&project, Time::from_millis(100), [160, 120], Some(&gpu)).unwrap();
    assert!(
        first.as_chunks::<4>().0.iter().any(|pixel| pixel[0] > 220),
        "finite prefix visibly renders"
    );
    let directory = output::Directory::new();
    let destination = directory.0.join("protected-scoped.mkv");
    std::fs::write(&destination, b"existing destination bytes").unwrap();
    let mut job = output::job(destination.clone(), output::video(None));
    job.range = (Time::from_millis(100), Time::from_millis(800));
    let mut completed = 0;
    let result = export(
        &project,
        &job,
        Some(&gpu),
        &AtomicBool::new(false),
        |progress| completed = progress.done,
    );
    assert!(
        matches!(
            result,
            Err(ExportError::AudioLevels(LevelError::NonFiniteSamples))
        ),
        "{result:?}"
    );
    assert!(
        (1..7).contains(&completed),
        "a real prefix must precede the later source failure: {completed}"
    );
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        b"existing destination bytes"
    );
    assert_eq!(std::fs::read_dir(&directory.0).unwrap().count(), 1);
    let output_path = directory.0.clone();
    drop(directory);
    assert!(!output_path.exists());
    drop(input);
    assert!(!path.exists());
    assert!(!path.parent().unwrap().exists());
}
