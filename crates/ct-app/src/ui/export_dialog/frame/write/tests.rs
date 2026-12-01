use super::*;
use ct_model::{Annotation, Clip, ClipSource, Project, Time};

mod audio_sources;
mod caption_fade;
mod motion_blur;
mod scoped_audio;
mod spectrum;
mod spectrum_motion;

fn task(path: std::path::PathBuf) -> FrameTask {
    task_with_annotation(path, Annotation::audio_level_bars())
}

fn task_with_annotation(path: std::path::PathBuf, annotation: Annotation) -> FrameTask {
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project.settings.background = [31, 65, 117, 255];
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
    FrameTask {
        project,
        project_path: None,
        time: Time::from_seconds(0.5),
        size: [64, 48],
        path,
    }
}

#[test]
fn copied_track_matte_exports_the_same_pixels_after_project_reopen() {
    use ct_model::matte::{Matte, MatteMode, MatteSource};
    let directory = tempfile::tempdir().unwrap();
    let mut project = Project::default();
    let size = [64, 48];
    project.settings.canvas = size;
    let timeline = &mut project.timeline;
    timeline.add_track(2);
    timeline.add_track(3);
    timeline.tracks[0].hidden = true;
    timeline.tracks[2].hidden = true;
    let color = |rgba| {
        Clip::new(
            Time::ZERO,
            Time::from_seconds(1.0),
            ClipSource::Color(rgba),
            Time::ZERO,
            None,
        )
    };
    let mask = timeline.insert_clip(0, color([255; 4])).unwrap();
    let mut foreground = color([255, 0, 0, 255]);
    foreground.effects.matte = Some(Matte {
        source: MatteSource::Track(timeline.tracks[0].id),
        mode: MatteMode::Alpha,
    });
    let owner = timeline.insert_clip(1, foreground).unwrap();
    let copy = timeline.copy_clips(&[mask, owner]);
    timeline.paste(&copy, Time::from_seconds(2.0), 2).unwrap();
    let path = directory.path().join("masked.ctproj");
    project.save(&path).unwrap();
    let project = Project::load(&path).unwrap();
    let render = |seconds, name| {
        let destination = directory.path().join(name);
        FrameTask {
            project: project.clone(),
            project_path: Some(path.clone()),
            time: Time::from_seconds(seconds),
            size,
            path: destination.clone(),
        }
        .write(&AtomicBool::new(false))
        .unwrap();
        image::open(destination).unwrap().into_rgba8()
    };
    let source = render(0.5, "source.png");
    assert_eq!(source.get_pixel(32, 24).0, [255, 0, 0, 255]);
    assert_eq!(source, render(2.5, "copy.png"));
}

#[test]
fn actual_png_writer_publishes_the_complete_canonical_frame() {
    let mut waveform = Annotation::audio_waveform();
    waveform.size = [48.0, 32.0];
    waveform.style.fill = Some([220, 50, 180, 255]);
    for (annotation, requires_trace) in [(Annotation::audio_level_bars(), false), (waveform, true)]
    {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("frame.png");
        let task = task_with_annotation(path.clone(), annotation);
        let expected =
            ct_engine::export::render_frame(&task.project, task.time, task.size, None).unwrap();
        task.write(&AtomicBool::new(false)).unwrap();
        let png = image::open(&path).unwrap().into_rgba8();
        assert_eq!(png.dimensions(), (64, 48));
        let actual = png.as_raw();
        if requires_trace {
            let mut counts = [0usize; 2];
            for (index, pixel) in actual.as_chunks::<4>().0.iter().enumerate() {
                if pixel[0] > 120 && pixel[1] < 65 && pixel[2] > 130 {
                    counts[usize::from(index / 64 >= 24)] += 1;
                }
            }
            assert!(
                counts.into_iter().all(|count| count > 20),
                "known silence must draw both waveform zero traces: {counts:?}"
            );
        }
        assert_eq!(actual.len(), expected.len());
        assert!(
            actual.iter().zip(&expected).all(|(a, b)| a == b),
            "PNG differs from canonical frame"
        );
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}

#[test]
fn partly_transparent_pixels_are_written_with_straight_alpha() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("transparent.png");
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    // The canvas background alpha can be lowered in the project properties.
    project.settings.background = [0, 0, 0, 0];
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Color([255, 255, 255, 128]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let task = FrameTask {
        project,
        project_path: None,
        time: Time::from_seconds(0.5),
        size: [64, 48],
        path: path.clone(),
    };
    // The renderer's frame is premultiplied ...
    let rendered =
        ct_engine::export::render_frame(&task.project, task.time, task.size, None).unwrap();
    assert_eq!(&rendered[(24 * 64 + 32) * 4..][..4], &[128, 128, 128, 128]);
    task.write(&AtomicBool::new(false)).unwrap();
    // ... while PNG stores straight alpha: half-transparent white, not gray.
    let png = image::open(&path).unwrap().into_rgba8();
    assert!(png.pixels().all(|pixel| pixel.0 == [255, 255, 255, 128]));
}

#[test]
fn cancellation_after_render_publishes_nothing_and_existing_files_are_preserved() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("cancelled.png");
    let cancel = AtomicBool::new(false);
    let result = task(path.clone()).write_with(&cancel, |task, cancel| {
        cancel.store(true, Ordering::Relaxed);
        Ok(vec![0; task.size[0] as usize * task.size[1] as usize * 4])
    });
    assert!(result.is_err());
    assert!(!path.exists());
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    std::fs::write(&path, b"previous output").unwrap();
    assert!(
        task(path.clone())
            .write_with(&AtomicBool::new(false), |_, _| {
                panic!("existing output cannot start rendering")
            })
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"previous output");
}

#[test]
fn a_destination_created_during_render_is_not_clobbered_and_staging_is_removed() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("raced.png");
    let result = task(path.clone()).write_with(&AtomicBool::new(false), |task, _| {
        std::fs::write(&task.path, b"new concurrent output").unwrap();
        Ok(vec![0; task.size[0] as usize * task.size[1] as usize * 4])
    });
    assert!(result.is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"new concurrent output");
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}
