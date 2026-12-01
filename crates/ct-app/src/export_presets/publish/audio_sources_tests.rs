use super::*;
use ct_model::{Annotation, Clip, ClipSource, Time, annotation::AudioVisualizerSource};

#[test]
fn visual_binding_refusal_precedes_single_cli_staging_and_is_localized() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    let mut annotation = Annotation::audio_waveform();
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
    let parent = directory.path().join("not-created");
    let output = parent.join("out.mkv");
    let options = crate::export_presets::ExportOptions {
        format: crate::export_presets::Format::MkvH264,
        hardware: false,
        ..Default::default()
    };
    let job = crate::export_presets::build_job(&project, &options, output).unwrap();
    let mut progress = 0;
    let error =
        export_new_file(&project, &job, &AtomicBool::new(false), |_| progress += 1).unwrap_err();
    let messages: Vec<_> = ct_i18n::Language::ALL
        .into_iter()
        .map(|language| {
            ct_i18n::Translator::new(language).format("audio-source-export-unavailable", None)
        })
        .collect();
    assert!(messages.contains(&error), "{error}");
    assert!(
        messages
            .iter()
            .all(|message| message != "audio-source-export-unavailable")
    );
    assert_eq!(progress, 0);
    assert!(
        !parent.exists(),
        "preflight must run before caller-owned staging"
    );
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}
