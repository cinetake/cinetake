use super::*;

#[test]
fn publisher_uses_one_run_project_for_cues_and_video_and_only_inner_job_turns_off() {
    let directory = tempfile::tempdir().unwrap();
    let mut built = support::project();
    built.timeline.captions.cues[0].text = "BUILD_ONLY".into();
    let job = support::soft_job(&built, directory.path());
    let mut current = built.clone();
    current.timeline.captions.cues[0].text = "RUN_ONLY".into();
    let before = current.clone();
    let mut rendered = false;
    let mut packed = false;
    publish::run_using(
        &current,
        &job,
        &AtomicBool::new(false),
        &mut |progress| {
            assert!(
                !job.destination.exists(),
                "no partial public archive at {progress:?}"
            );
        },
        |project, inner, cancel, progress| {
            assert_eq!(project, &current);
            assert_eq!(
                inner.captions,
                CaptionExport::Off,
                "switchable text must not be baked or embedded"
            );
            assert_eq!(job.render_job().captions, CaptionExport::Soft);
            rendered = true;
            fixture::render(project, inner, cancel, progress)
        },
        |target, documents, video, cancel, progress| {
            assert!(documents.html.contains("RUN_ONLY</span>"));
            assert!(!documents.html.contains("BUILD_ONLY"));
            packed = true;
            archive::write(target, documents, video, cancel, progress)
        },
    )
    .unwrap();
    assert!(rendered && packed);
    let html = support::read_html(&job.destination);
    assert!(html.contains("RUN_ONLY</span>") && !html.contains("BUILD_ONLY"));
    assert_eq!(current, before);
    assert_eq!(fixture::names(directory.path()), ["delivery.zip"]);
}

#[test]
fn soft_cancel_and_late_collision_retain_the_existing_atomic_publish_contract() {
    for collision in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let project = support::project();
        let job = support::soft_job(&project, directory.path());
        let cancel = AtomicBool::new(false);
        let mut reached = false;
        let result = publish::run_using(
            &project,
            &job,
            &cancel,
            &mut |progress| {
                if progress == Progress::Publishing {
                    reached = true;
                    if collision {
                        fs::OpenOptions::new()
                            .create_new(true)
                            .write(true)
                            .open(&job.destination)
                            .unwrap()
                            .write_all(b"foreign owner")
                            .unwrap();
                    } else {
                        cancel.store(true, Ordering::Relaxed);
                    }
                }
            },
            |project, inner, cancel, progress| {
                assert_eq!(inner.captions, CaptionExport::Off);
                fixture::render(project, inner, cancel, progress)
            },
            |target, documents, video, cancel, progress| {
                assert!(documents.html.contains("id=\"caption-cues\""));
                archive::write(target, documents, video, cancel, progress)
            },
        );
        assert!(reached, "actual final publication boundary reached");
        if collision {
            assert!(matches!(
                result,
                Err(HtmlError::Validation(ValidationError::Exists(_)))
            ));
            assert_eq!(fs::read(&job.destination).unwrap(), b"foreign owner");
            assert_eq!(fixture::names(directory.path()), ["delivery.zip"]);
        } else {
            assert!(matches!(result, Err(HtmlError::Cancelled)));
            assert!(fixture::names(directory.path()).is_empty());
        }
    }
}
