use super::*;
use ct_model::{Annotation, Clip, ClipSource, Time, annotation::AudioVisualizerSource};

#[test]
fn visual_binding_failure_skips_batch_renderer_while_audio_only_job_continues() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    let mut annotation = Annotation::audio_level_bars();
    annotation.audio_source = AudioVisualizerSource::Unbound;
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let source = directory.path().join("generated.ctproj");
    project.save(&source).unwrap();
    let items: Vec<_> = [
        (crate::export_presets::Format::MkvH264, "refused.mkv"),
        (crate::export_presets::Format::AudioWav, "audio.wav"),
    ]
    .into_iter()
    .map(|(format, name)| Item {
        delivery: crate::export_delivery::Delivery::File,
        project: source.clone(),
        output: directory.path().join(name),
        options: ExportOptions {
            format,
            hardware: false,
            ..Default::default()
        },
    })
    .collect();
    let mut calls = 0;
    let outcomes = run_with(
        &items,
        &AtomicBool::new(false),
        |_| {},
        |_, job, _, _| {
            assert!(
                matches!(job.kind, ExportKind::Audio(_)),
                "visual refusal must precede renderer/GPU startup"
            );
            calls += 1;
            fs::write(&job.path, b"generated audio stub").unwrap();
            Ok(())
        },
    );
    assert_eq!(calls, 1);
    let Outcome::Failed(Failure::Export(message)) = &outcomes[0] else {
        panic!("expected localized refusal: {:?}", outcomes[0]);
    };
    assert!(ct_i18n::Language::ALL.into_iter().any(|language| {
        ct_i18n::Translator::new(language).format("audio-source-export-unavailable", None)
            == *message
    }));
    assert_eq!(outcomes[1], Outcome::Completed);
    assert!(!items[0].output.exists());
    assert_eq!(fs::read(&items[1].output).unwrap(), b"generated audio stub");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2);
}
