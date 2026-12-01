use super::*;

#[test]
fn archive_contains_only_fixed_entries_and_publishes_after_all_phases() {
    let directory = tempfile::tempdir().unwrap();
    let project = fixture::project();
    let before = project.clone();
    let job = fixture::job(&project, directory.path());
    let mut events = Vec::new();
    fixture::run(&project, &job, &AtomicBool::new(false), &mut |event| {
        assert!(
            !job.destination.exists(),
            "no partial destination at any progress phase"
        );
        events.push(event);
    })
    .unwrap();
    assert!(matches!(events.first(), Some(Progress::Rendering(_))));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Progress::Packaging {
        completed_bytes, total_bytes
    } if completed_bytes == total_bytes && *total_bytes > 0))
    );
    assert!(matches!(events.last(), Some(Progress::Publishing)));
    assert_eq!(fixture::names(directory.path()), ["delivery.zip"]);
    let file = fs::File::open(&job.destination).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    assert_eq!(archive.len(), 4);
    for (index, expected) in ["index.html", "player.css", "player.js", "video.mp4"]
        .iter()
        .enumerate()
    {
        let mut entry = archive.by_index(index).unwrap();
        assert_eq!(entry.name().unwrap(), *expected);
        assert_eq!(entry.compression(), zip::CompressionMethod::Stored);
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        if *expected == "video.mp4" {
            assert_eq!(bytes, vec![0x5a; archive::BUFFER_BYTES + 17]);
        } else {
            let text = std::str::from_utf8(&bytes).unwrap();
            assert!(!text.contains(&directory.path().to_string_lossy().to_string()));
        }
    }
    assert_eq!(project, before);
}

#[test]
fn cancellation_before_render_during_render_copy_and_publish_removes_only_staging() {
    for stage in 0..4 {
        let directory = tempfile::tempdir().unwrap();
        let project = fixture::project();
        let job = fixture::job(&project, directory.path());
        let cancel = AtomicBool::new(stage == 0);
        let mut saw_stage = stage == 0;
        let result = fixture::run(&project, &job, &cancel, &mut |progress| {
            let reached = matches!(
                (stage, progress),
                (1, Progress::Rendering(_)) | (3, Progress::Publishing)
            ) || matches!((stage, progress), (2, Progress::Packaging {
                    completed_bytes, total_bytes
                }) if completed_bytes > 0 && completed_bytes < total_bytes);
            if reached {
                saw_stage = true;
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert!(saw_stage, "cancellation stage {stage} was actually reached");
        assert!(matches!(result, Err(HtmlError::Cancelled)), "{result:?}");
        assert!(fixture::names(directory.path()).is_empty());
    }
}

#[test]
fn destination_collision_at_commit_preserves_foreign_bytes_and_cleans_staging() {
    let directory = tempfile::tempdir().unwrap();
    let project = fixture::project();
    let job = fixture::job(&project, directory.path());
    let result = fixture::run(&project, &job, &AtomicBool::new(false), &mut |progress| {
        if progress == Progress::Publishing {
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&job.destination)
                .unwrap()
                .write_all(b"collision owner")
                .unwrap();
        }
    });
    assert!(matches!(
        result,
        Err(HtmlError::Validation(ValidationError::Exists(_)))
    ));
    assert_eq!(fs::read(&job.destination).unwrap(), b"collision owner");
    assert_eq!(fixture::names(directory.path()), ["delivery.zip"]);
    assert!(matches!(
        build_job(
            &project,
            &fixture::options(),
            job.destination.clone(),
            "T",
            Language::English
        ),
        Err(HtmlError::Validation(ValidationError::Exists(_)))
    ));
}

#[test]
fn renderer_and_zip_write_errors_leave_no_final_or_owned_temporary_files() {
    for fail_render in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let project = fixture::project();
        let job = fixture::job(&project, directory.path());
        let result = publish::run_using(
            &project,
            &job,
            &AtomicBool::new(false),
            &mut |_| {},
            |project, video, cancel, progress| {
                fixture::render(project, video, cancel, progress)?;
                if fail_render {
                    Err(HtmlError::Render("injected renderer failure".into()))
                } else {
                    Ok(())
                }
            },
            |target, _, _, _, _| {
                target.write_all(b"incomplete ZIP")?;
                Err(io::Error::from(io::ErrorKind::WriteZero).into())
            },
        );
        assert!(result.is_err());
        assert!(fixture::names(directory.path()).is_empty());
    }
}

#[test]
fn a_source_destination_is_rejected_before_staging_even_when_absent() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = fixture::project();
    let path = directory.path().join("source.zip");
    project.media.push(ct_model::MediaItem {
        id: ct_model::MediaId(1),
        path: path.clone(),
        name: "protected".into(),
        cursor: None,
        info: ct_model::MediaInfo {
            duration: ct_model::Time::ZERO,
            container: "generated".into(),
            video: Vec::new(),
            audio: Vec::new(),
            file_size: 0,
            is_still_image: false,
        },
        provenance: None,
    });
    assert!(matches!(
        build_job(&project, &fixture::options(), path, "T", Language::English),
        Err(HtmlError::Validation(ValidationError::Source))
    ));
    assert!(fixture::names(directory.path()).is_empty());
}
