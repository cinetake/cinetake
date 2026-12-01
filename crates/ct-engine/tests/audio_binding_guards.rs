//! Saved bindings cannot silently borrow the enclosing composition's audio.
use ct_engine::annotations::AnnotationCache;
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::export::{
    ExportError, ExportKind, export, render_frame, validate_visual_audio_sources,
};
use ct_engine::scene_cache::SceneCache;
use ct_model::annotation::AudioVisualizerSource;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Group, Project, Time, Timeline};
use ct_render::{LayerContent, Scene};
use std::sync::atomic::AtomicBool;

#[path = "export_audio_levels/support.rs"]
mod output;
use output::{Directory, job, video};

fn clip(annotation: Annotation) -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(2.0),
        ClipSource::Annotation(Box::new(annotation)),
        Time::ZERO,
        None,
    )
}
fn project(source: AudioVisualizerSource, nested: bool) -> Project {
    let mut project = Project::default();
    project.settings.canvas = [160, 120];
    let mut annotation = Annotation::audio_waveform();
    annotation.size = [100.0, 70.0];
    annotation.audio_source = source;
    if nested {
        let mut timeline = Timeline::with_tracks(2);
        timeline.insert_clip(0, clip(annotation)).unwrap();
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(2.0),
                    ClipSource::Group(Box::new(Group::new(timeline))),
                    Time::ZERO,
                    Some(Time::from_seconds(2.0)),
                ),
            )
            .unwrap();
    } else {
        project.timeline.insert_clip(0, clip(annotation)).unwrap();
    }
    project
}
fn image_count(scene: &Scene) -> usize {
    scene
        .layers
        .iter()
        .map(|layer| match &layer.content {
            LayerContent::PremultipliedImage(_) => 1,
            LayerContent::Composition(child) => image_count(child),
            _ => 0,
        })
        .sum()
}

#[test]
fn cached_composition_rasters_are_not_reused_for_bound_or_unbound_annotations() {
    let waveform = [ct_draw::WaveformBucket {
        min: [-0.5; 2],
        max: [0.75; 2],
    }; 100];
    let spectrum = [[0.75; 32]; 2];
    for mut annotation in [
        Annotation::audio_level_bars(),
        Annotation::audio_waveform(),
        Annotation::audio_spectrum(),
        Annotation::shape(
            ct_model::annotation::ShapeKind::Rectangle,
            [240, 30, 90, 255],
        ),
    ] {
        let mut cache = AnnotationCache::new();
        let original = cache
            .image_at_with_audio_signals(
                ClipId(1),
                &annotation,
                1.0,
                Time::ZERO,
                Some([0.5; 2]),
                Some(&waveform),
                Some(&spectrum),
            )
            .unwrap()
            .0;
        assert!(
            original
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 0)
        );
        for source in [
            AudioVisualizerSource::TrackPreMaster(ct_model::TrackId(1)),
            AudioVisualizerSource::Unbound,
        ] {
            annotation.audio_source = source;
            assert!(
                cache
                    .image_at_with_audio_signals(
                        ClipId(1),
                        &annotation,
                        1.0,
                        Time::ZERO,
                        Some([0.5; 2]),
                        Some(&waveform),
                        Some(&spectrum)
                    )
                    .is_none()
            );
        }
        annotation.audio_source = AudioVisualizerSource::Composition;
        let restored = cache
            .image_at_with_audio_signals(
                ClipId(1),
                &annotation,
                1.0,
                Time::ZERO,
                Some([0.5; 2]),
                Some(&waveform),
                Some(&spectrum),
            )
            .unwrap()
            .0;
        assert_eq!(
            restored.serial, original.serial,
            "unsupported requests must return before replacing a valid cache entry"
        );
    }
}

#[test]
fn nested_scene_never_routes_outer_signal_into_a_saved_local_binding() {
    let waveform = [ct_draw::WaveformBucket {
        min: [-0.25; 2],
        max: [0.5; 2],
    }; 100];
    let mut cache = SceneCache::new();
    for source in [
        AudioVisualizerSource::Composition,
        AudioVisualizerSource::TrackPreMaster(ct_model::TrackId(1)),
        AudioVisualizerSource::Unbound,
        AudioVisualizerSource::Composition,
    ] {
        let project = project(source, true);
        let scene = build_scene_with_options(
            &project,
            Time::from_millis(500),
            1.0,
            &mut cache,
            |_| None,
            SceneOptions {
                audio_waveform: Some(&waveform),
                ..Default::default()
            },
        );
        assert_eq!(image_count(&scene), usize::from(source.is_composition()));
    }
}

#[test]
fn visual_exports_refuse_before_creating_output_or_parent_and_audio_only_stays_valid() {
    let directory = Directory::new();
    for (index, source) in [
        AudioVisualizerSource::TrackPreMaster(ct_model::TrackId(999)),
        AudioVisualizerSource::Unbound,
    ]
    .into_iter()
    .enumerate()
    {
        let project = project(source, true);
        assert!(matches!(
            validate_visual_audio_sources(&project),
            Err(ExportError::AudioSourceUnavailable | ExportError::AudioScope(_))
        ));
        let audio = ct_media::AudioSettings {
            encoder: "pcm_s16le".into(),
            sample_rate: 48_000,
            channels: 2,
            bitrate: None,
        };
        for (kind_index, kind) in [video(None), video(Some(audio.clone())), ExportKind::Gif]
            .into_iter()
            .enumerate()
        {
            let parent = directory.0.join(format!("refused-{index}-{kind_index}"));
            let path = parent.join(if matches!(kind, ExportKind::Gif) {
                "out.gif"
            } else {
                "out.mkv"
            });
            let mut progress = 0;
            let result = export(
                &project,
                &job(path.clone(), kind),
                None,
                &AtomicBool::new(false),
                |_| progress += 1,
            );
            let created_parent = parent.exists();
            // Also clean the deliberately failing omission run before assertions.
            if path.exists() {
                std::fs::remove_file(&path).unwrap();
            }
            if created_parent {
                std::fs::remove_dir(&parent).unwrap();
            }
            assert!(
                matches!(
                    result,
                    Err(ExportError::AudioSourceUnavailable | ExportError::AudioScope(_))
                ),
                "{result:?}"
            );
            assert_eq!(progress, 0);
            assert!(
                !created_parent,
                "refusal must precede staging and parent creation"
            );
        }
        assert!(matches!(
            render_frame(&project, Time::from_millis(500), [160, 120], None),
            Err(ExportError::AudioSourceUnavailable | ExportError::AudioScope(_))
        ));
        let path = directory.0.join(format!("audio-{index}.mkv"));
        export(
            &project,
            &job(path.clone(), ExportKind::Audio(audio)),
            None,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        assert!(
            std::fs::metadata(&path).unwrap().len() > 0,
            "visual binding must not block audio-only export"
        );
    }
    let ordinary = project(AudioVisualizerSource::Composition, false);
    assert!(validate_visual_audio_sources(&ordinary).is_ok());
}

#[test]
fn binding_refusal_preserves_existing_output_and_scans_hidden_out_of_range_children() {
    let directory = Directory::new();
    let mut project = project(AudioVisualizerSource::Unbound, true);
    project.timeline.tracks[0].hidden = true;
    project.timeline.tracks[0].clips[0].start = Time::from_seconds(20.0);
    let path = directory.0.join("protected.mkv");
    std::fs::write(&path, b"existing output").unwrap();
    let export_job = job(path.clone(), video(None));
    assert!(matches!(
        export(&project, &export_job, None, &AtomicBool::new(false), |_| {}),
        Err(ExportError::AudioSourceUnavailable)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), b"existing output");
    assert!(matches!(
        export(&project, &export_job, None, &AtomicBool::new(true), |_| {}),
        Err(ExportError::Cancelled)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), b"existing output");
}

#[test]
fn valid_local_sources_pass_export_admission_without_device_access() {
    for nested in [false, true] {
        let project = project(
            AudioVisualizerSource::TrackPreMaster(ct_model::TrackId(1)),
            nested,
        );
        validate_visual_audio_sources(&project).unwrap();
    }
}
