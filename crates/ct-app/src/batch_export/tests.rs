use super::*;
use ct_model::{Clip, ClipSource, FrameRate, Time};

fn project(path: &Path, size: [u32; 2], rate: FrameRate) {
    let mut project = Project::default();
    project.settings.canvas = size;
    project.settings.frame_rate = rate;
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Color([255, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.save(path).unwrap();
}

fn item(root: &Path, name: &str) -> Item {
    let source = root.join(format!("{name}.ctproj"));
    project(&source, [320, 180], FrameRate::FPS_25);
    Item {
        delivery: crate::export_delivery::Delivery::File,
        project: source,
        output: root.join(format!("{name}.mp4")),
        options: ExportOptions::default(),
    }
}

#[test]
fn serial_jobs_keep_presets_project_defaults_and_report_independent_failures() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let mut a = item(root, "a");
    a.options.hardware = false;
    a.options.captions = ct_engine::captions::CaptionExport::Soft;
    a.options.range = Some((Time::from_seconds(0.2), Time::from_seconds(0.8)));
    a.options.chapters = false;
    let mut b = item(root, "b");
    project(&b.project, [200, 300], FrameRate::FPS_60);
    b.options.quality = crate::export_presets::Quality::Small;
    let c = item(root, "c");
    let items = [a, b, c];
    let mut calls = Vec::new();
    let mut events = Vec::new();
    let outcomes = run_with(
        &items,
        &AtomicBool::new(false),
        |event| events.push(event),
        |project, job, _, progress| {
            let index = calls.len();
            let mut expected = build_job(project, &items[index].options, job.path.clone()).unwrap();
            expected.path = job.path.clone();
            assert_eq!(*job, expected);
            assert_eq!(job.path.extension(), items[index].output.extension());
            assert_ne!(job.path, items[index].output);
            calls.push((job.size, job.frame_rate));
            fs::write(&job.path, b"complete bytes").unwrap();
            progress(Progress {
                done: 1,
                total: 2,
                elapsed: std::time::Duration::from_secs(1),
            });
            if index == 1 {
                Err(ExportError::Empty)
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(
        calls,
        vec![
            ([320, 180], FrameRate::FPS_25),
            ([200, 300], FrameRate::FPS_60),
            ([320, 180], FrameRate::FPS_25)
        ]
    );
    assert!(matches!(
        outcomes.as_slice(),
        [
            Outcome::Completed,
            Outcome::Failed(Failure::Export(_)),
            Outcome::Completed
        ]
    ));
    assert_eq!(fs::read(&items[0].output).unwrap(), b"complete bytes");
    assert!(!items[1].output.exists());
    assert!(items[2].output.exists());
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, Event::Started { .. }))
            .count(),
        3
    );
    assert!(!fs::read_dir(root).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".ct-export-")
    }));
}

#[test]
fn cancellation_preserves_completed_outputs_and_skips_remaining_jobs() {
    let directory = tempfile::tempdir().unwrap();
    let items: Vec<_> = ["a", "b", "c"]
        .into_iter()
        .map(|name| item(directory.path(), name))
        .collect();
    let cancel = AtomicBool::new(false);
    let mut calls = 0;
    let outcomes = run_with(
        &items,
        &cancel,
        |_| {},
        |_, job, _, _| {
            calls += 1;
            fs::write(&job.path, b"bytes").unwrap();
            if calls == 2 {
                cancel.store(true, Ordering::Relaxed);
            }
            Ok(())
        },
    );
    assert_eq!(calls, 2);
    assert_eq!(
        outcomes,
        vec![Outcome::Completed, Outcome::Cancelled, Outcome::Cancelled]
    );
    assert!(items[0].output.exists());
    assert!(!items[1].output.exists());
    assert!(!items[2].output.exists());
}

#[test]
fn a_panicking_export_fails_only_its_own_project() {
    let directory = tempfile::tempdir().unwrap();
    let items = [item(directory.path(), "a"), item(directory.path(), "b")];
    let mut finished = Vec::new();
    let mut calls = 0;
    let outcomes = run_with(
        &items,
        &AtomicBool::new(false),
        |event| {
            if let Event::Finished { index, outcome } = event {
                finished.push((index, outcome));
            }
        },
        |_, job, _, _| {
            calls += 1;
            if calls == 1 {
                fs::write(&job.path, b"partial bytes").unwrap();
                // A driver reset can make a readback panic.
                panic!("synthetic device loss");
            }
            fs::write(&job.path, b"complete bytes").unwrap();
            Ok(())
        },
    );
    assert!(matches!(
        outcomes.as_slice(),
        [Outcome::Failed(Failure::Export(_)), Outcome::Completed]
    ));
    assert_eq!(
        finished.iter().map(|(index, _)| *index).collect::<Vec<_>>(),
        [0, 1],
        "every project gets an outcome"
    );
    assert!(!items[0].output.exists());
    assert_eq!(fs::read(&items[1].output).unwrap(), b"complete bytes");
    assert!(!fs::read_dir(directory.path()).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".ct-export-")
    }));
}

#[test]
fn a_gpu_error_or_panic_replaces_the_shared_device_for_the_next_project() {
    let directory = tempfile::tempdir().unwrap();
    let items: Vec<_> = ["a", "b", "c", "d"]
        .into_iter()
        .map(|name| item(directory.path(), name))
        .collect();
    let mut created = 0;
    let mut devices = Vec::new();
    let outcomes = run_with_device_in_language(
        &items,
        ct_i18n::language(),
        &AtomicBool::new(false),
        |_| {},
        || {
            created += 1;
            Ok(created)
        },
        |_, job, device, _, _| {
            devices.push(device.copied());
            match devices.len() {
                // A lost device fails its readback with a GPU error, not a panic.
                1 => Err(ExportError::Gpu("synthetic device loss".into())),
                2 => Err(ExportError::Empty),
                3 => panic!("synthetic driver reset"),
                _ => {
                    fs::write(&job.path, b"complete bytes").unwrap();
                    Ok(())
                }
            }
        },
    );
    assert_eq!(
        devices,
        [Some(1), Some(2), Some(2), Some(3)],
        "only a GPU error or a panic discards the shared device"
    );
    assert_eq!(created, 3);
    assert!(matches!(
        outcomes.as_slice(),
        [
            Outcome::Failed(Failure::Export(_)),
            Outcome::Failed(Failure::Export(_)),
            Outcome::Failed(Failure::Export(_)),
            Outcome::Completed
        ]
    ));
    assert_eq!(fs::read(&items[3].output).unwrap(), b"complete bytes");
}

#[test]
fn existing_duplicate_and_racing_destinations_are_never_overwritten() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let a = item(root, "a");
    let mut b = item(root, "b");
    b.output = a.output.clone();
    let c = item(root, "c");
    fs::write(&c.output, b"keep me").unwrap();
    let outcomes = run_with(
        &[a.clone(), b, c.clone()],
        &AtomicBool::new(false),
        |_| {},
        |_, _, _, _| panic!("preflight must reject all three"),
    );
    assert!(matches!(
        outcomes.as_slice(),
        [
            Outcome::Failed(Failure::DuplicateOutput(_)),
            Outcome::Failed(Failure::DuplicateOutput(_)),
            Outcome::Failed(Failure::OutputExists(_))
        ]
    ));
    assert_eq!(fs::read(c.output).unwrap(), b"keep me");
    let outcomes = run_with(
        std::slice::from_ref(&a),
        &AtomicBool::new(false),
        |_| {},
        |_, job, _, _| {
            fs::write(&job.path, b"rendered").unwrap();
            fs::write(&a.output, b"racing writer").unwrap();
            Ok(())
        },
    );
    assert!(matches!(
        outcomes.as_slice(),
        [Outcome::Failed(Failure::OutputExists(_))]
    ));
    assert_eq!(fs::read(a.output).unwrap(), b"racing writer");
}

#[test]
fn missing_nested_dependencies_and_invalid_projects_fail_without_export() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let a = item(root, "a");
    let mut document = Project::load(&a.project).unwrap();
    document.timeline.tracks[0].clips[0].effects.lut = Some(ct_model::effects::LutFilter {
        path: root.join("missing.cube"),
        strength: 1.0,
    });
    let child = document.timeline.tracks[0].clips[0].id;
    document.timeline.group_clips(&[child]).unwrap();
    document.save(&a.project).unwrap();
    let b = item(root, "b");
    fs::write(&b.project, b"invalid JSON").unwrap();
    let outcomes = run_with(
        &[a, b],
        &AtomicBool::new(false),
        |_| {},
        |_, _, _, _| panic!("missing media must not be silently omitted"),
    );
    assert!(matches!(
        outcomes.as_slice(),
        [
            Outcome::Failed(Failure::MissingFile(_)),
            Outcome::Failed(Failure::Project(_))
        ]
    ));
}
