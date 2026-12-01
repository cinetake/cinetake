use super::*;

#[test]
fn typed_renderer_cancellation_latches_remaining_file_rows_without_setting_atomic() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let items = [
        item(root, "prefix", Delivery::File, CaptionExport::Off),
        item(root, "typed-cancel", Delivery::File, CaptionExport::Off),
        item(root, "never-render", Delivery::File, CaptionExport::Off),
    ];
    let cancel = AtomicBool::new(false);
    let mut calls = 0;
    let outcomes = run_with_in_language(
        &items,
        Language::German,
        &cancel,
        |_| {},
        |project, job, cancel, progress| {
            calls += 1;
            if calls == 2 {
                fs::write(&job.path, b"partial owned render").unwrap();
                Err(ExportError::Cancelled)
            } else {
                render_stub(project, job, cancel, progress)
            }
        },
    );
    assert_eq!(
        calls, 2,
        "a typed cancellation stops later renderers even without an atomic flag"
    );
    assert_eq!(
        outcomes,
        [Outcome::Completed, Outcome::Cancelled, Outcome::Cancelled]
    );
    assert!(
        !cancel.load(Ordering::Relaxed),
        "the queue need not mutate its caller's cancellation flag"
    );
    assert!(items[0].output.is_file());
    assert!(!items[1].output.exists() && !items[2].output.exists());
    no_staging(root);
    directory.close().unwrap();
}

#[test]
fn racing_html_destination_at_publishing_is_preserved_and_later_file_runs() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let items = [
        item(root, TITLE, Delivery::Html5, CaptionExport::Soft),
        item(root, "after-race", Delivery::File, CaptionExport::Off),
    ];
    let mut published_stage = false;
    let mut calls = 0;
    let outcomes = run_with_in_language(
        &items,
        Language::German,
        &AtomicBool::new(false),
        |event| {
            if matches!(
                event,
                Event::Progress {
                    index: 0,
                    progress: DeliveryProgress::Publishing
                }
            ) {
                assert!(!items[0].output.exists());
                fs::write(&items[0].output, b"external racing destination").unwrap();
                published_stage = true;
            }
        },
        |project, job, cancel, progress| {
            calls += 1;
            render_stub(project, job, cancel, progress)
        },
    );
    assert!(published_stage);
    assert_eq!(calls, 2);
    assert!(matches!(
        outcomes.as_slice(),
        [
            Outcome::Failed(Failure::OutputExists(_)),
            Outcome::Completed
        ]
    ));
    assert_eq!(
        fs::read(&items[0].output).unwrap(),
        b"external racing destination"
    );
    assert!(items[1].output.is_file());
    no_staging(root);
    directory.close().unwrap();
}

#[test]
fn cancellation_after_finished_publication_does_not_relabel_the_completed_zip() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let items = [
        item(root, TITLE, Delivery::Html5, CaptionExport::Soft),
        item(root, "after-completed", Delivery::File, CaptionExport::Off),
    ];
    let cancel = AtomicBool::new(false);
    let mut finished = false;
    let mut calls = 0;
    let outcomes = run_with_in_language(
        &items,
        Language::German,
        &cancel,
        |event| {
            if matches!(
                event,
                Event::Finished {
                    index: 0,
                    outcome: Outcome::Completed
                }
            ) {
                assert!(
                    items[0].output.is_file(),
                    "Completed follows actual publication"
                );
                finished = true;
                cancel.store(true, Ordering::Relaxed);
            }
        },
        |project, job, cancel, progress| {
            calls += 1;
            render_stub(project, job, cancel, progress)
        },
    );
    assert!(finished);
    assert_eq!(calls, 1);
    assert_eq!(outcomes, [Outcome::Completed, Outcome::Cancelled]);
    let files = archive(&items[0].output);
    assert_html(std::str::from_utf8(&files["index.html"]).unwrap());
    assert!(!items[1].output.exists());
    no_staging(root);
    directory.close().unwrap();
}
