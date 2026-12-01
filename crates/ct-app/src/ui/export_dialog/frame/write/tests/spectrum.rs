//! Actual generated-source PNG encoding, readback and staging cleanup.
use super::*;

use crate::spectrum_test_fixture as fixture;

#[test]
fn actual_spectrum_png_writer_uses_captured_time_and_keeps_frequency_geometry() {
    let source = fixture::ToneFixture::new(2, false);
    let directory = tempfile::tempdir().unwrap();
    let mut project = source.project();
    project.settings.canvas = [320, 180];
    project.settings.background = [0, 0, 0, 255];
    let mut annotation = Annotation::audio_spectrum();
    annotation.size = [288.0, 144.0];
    annotation.style.fill = Some([220, 50, 180, 255]);
    project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut images = Vec::new();
    for (index, seconds) in [0.2, 1.2].into_iter().enumerate() {
        let path = directory.path().join(format!("spectrum-{index}.png"));
        let task = FrameTask {
            project: project.clone(),
            project_path: None,
            time: Time::from_seconds(seconds),
            size: [320, 180],
            path: path.clone(),
        };
        let expected =
            ct_engine::export::render_frame(&task.project, task.time, task.size, None).unwrap();
        task.write(&AtomicBool::new(false)).unwrap();
        let png = image::open(&path).unwrap().into_rgba8();
        assert_eq!(png.dimensions(), (320, 180));
        assert_eq!(png.as_raw(), &expected);
        let mut colored = [0usize; 2];
        for (index, pixel) in png.as_raw().as_chunks::<4>().0.iter().enumerate() {
            if pixel[0] > 120 && pixel[1] < 65 && pixel[2] > 130 {
                colored[usize::from(index / 320 >= 90)] += 1;
            }
        }
        assert!(
            colored.into_iter().all(|count| count > 50),
            "both generated spectrum lanes must be visible: {colored:?}"
        );
        images.push(png);
        assert_eq!(
            std::fs::read_dir(directory.path()).unwrap().count(),
            index + 1
        );
    }
    assert_ne!(
        images[0], images[1],
        "equal levels with different frequencies must change PNG pixels"
    );
}
