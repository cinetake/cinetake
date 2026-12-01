use super::*;
use ct_model::{Annotation, Clip, ClipSource, Time, annotation::AudioVisualizerSource};

#[test]
fn unavailable_visualizer_refuses_before_html_staging_or_render_progress() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = fixture::project();
    let mut annotation = Annotation::audio_waveform();
    annotation.audio_source = AudioVisualizerSource::Unbound;
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_seconds(4.0),
                Time::from_seconds(1.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let parent = directory.path().join("not-created");
    let job = fixture::job(&project, &parent);
    let mut events = 0;
    let result = export_new_file(&project, &job, &AtomicBool::new(false), |_| events += 1);
    assert!(matches!(result, Err(HtmlError::Render(_))));
    assert_eq!(events, 0);
    assert!(!parent.exists());
    assert!(fixture::names(directory.path()).is_empty());
}
