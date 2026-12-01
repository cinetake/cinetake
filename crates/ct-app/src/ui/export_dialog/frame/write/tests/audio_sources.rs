use super::*;
use ct_model::annotation::AudioVisualizerSource;

#[test]
fn actual_png_path_refuses_unavailable_binding_before_creating_any_output() {
    let directory = tempfile::tempdir().unwrap();
    let parent = directory.path().join("not-created");
    let path = parent.join("frame.png");
    let mut annotation = Annotation::audio_spectrum();
    annotation.audio_source = AudioVisualizerSource::Unbound;
    let error = task_with_annotation(path, annotation)
        .write(&AtomicBool::new(false))
        .unwrap_err();
    assert!(ct_i18n::Language::ALL.into_iter().any(|language| {
        ct_i18n::Translator::new(language).format("audio-source-export-unavailable", None) == error
    }));
    assert!(!parent.exists());
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}
