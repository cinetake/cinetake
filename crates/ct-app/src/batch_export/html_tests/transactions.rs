use super::*;

#[test]
fn packaging_and_publication_cancellation_keep_completed_prefix_and_skip_tail() {
    for at_publication in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let items = [
            item(root, "completed", Delivery::File, CaptionExport::Off),
            item(root, TITLE, Delivery::Html5, CaptionExport::Soft),
            item(root, "skipped", Delivery::File, CaptionExport::Off),
        ];
        let sources: Vec<_> = items
            .iter()
            .map(|item| fs::read(&item.project).unwrap())
            .collect();
        let cancel = AtomicBool::new(false);
        let mut events = Vec::new();
        let mut renders = 0;
        let mut triggered = false;
        let outcomes = run_with_in_language(
            &items,
            Language::German,
            &cancel,
            |event| {
                if let Event::Progress { index: 1, progress } = &event {
                    let at_stage = if at_publication {
                        matches!(progress, DeliveryProgress::Publishing)
                    } else {
                        matches!(progress, DeliveryProgress::Packaging { completed_bytes, total_bytes }
                        if *completed_bytes > 0 && *completed_bytes < *total_bytes)
                    };
                    if at_stage {
                        assert!(!items[1].output.exists());
                        assert!(items[0].output.exists());
                        triggered = true;
                        cancel.store(true, Ordering::Relaxed);
                    }
                }
                events.push(event);
            },
            |project, job, cancel, progress| {
                renders += 1;
                render_stub(project, job, cancel, progress)
            },
        );
        assert!(
            triggered,
            "must reach the actual requested late publisher phase"
        );
        assert_eq!(renders, 2);
        assert_eq!(
            outcomes,
            [Outcome::Completed, Outcome::Cancelled, Outcome::Cancelled]
        );
        assert!(
            fs::read(&items[0].output)
                .unwrap()
                .iter()
                .all(|byte| *byte == 0x5a)
        );
        assert!(!items[1].output.exists() && !items[2].output.exists());
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, Event::Started { index: 2 }))
        );
        for (item, expected) in items.iter().zip(sources) {
            assert_eq!(fs::read(&item.project).unwrap(), expected);
        }
        no_staging(root);
        directory.close().unwrap();
    }
}

#[test]
fn html_profile_and_destination_failures_do_not_poison_later_file_rows() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let invalid = item(root, "ass", Delivery::Html5, CaptionExport::Ass);
    let first = item(root, "alias", Delivery::Html5, CaptionExport::Off);
    let mut second = item(root, "alias-other", Delivery::Html5, CaptionExport::Off);
    second.output = root.join("ALIAS.ZIP");
    let existing = item(root, "protected", Delivery::Html5, CaptionExport::Soft);
    fs::write(&existing.output, b"protected ZIP bytes").unwrap();
    let valid = item(root, "last", Delivery::File, CaptionExport::Off);
    let items = [invalid, first, second, existing, valid];
    let sources: Vec<_> = items
        .iter()
        .map(|item| fs::read(&item.project).unwrap())
        .collect();
    let mut calls = 0;
    let outcomes = run_with_in_language(
        &items,
        Language::German,
        &AtomicBool::new(false),
        |_| {},
        |project, job, cancel, progress| {
            calls += 1;
            render_stub(project, job, cancel, progress)
        },
    );
    assert_eq!(calls, 1, "invalid HTML rows may not enter render");
    assert!(matches!(
        outcomes.as_slice(),
        [
            Outcome::Failed(Failure::Export(_)),
            Outcome::Failed(Failure::DuplicateOutput(_)),
            Outcome::Failed(Failure::DuplicateOutput(_)),
            Outcome::Failed(Failure::OutputExists(_)),
            Outcome::Completed,
        ]
    ));
    assert!(!items[0].output.exists() && !items[1].output.exists() && !items[2].output.exists());
    assert_eq!(fs::read(&items[3].output).unwrap(), b"protected ZIP bytes");
    assert!(
        fs::read(&items[4].output)
            .unwrap()
            .iter()
            .all(|byte| *byte == 0x5a)
    );
    for (item, expected) in items.iter().zip(sources) {
        assert_eq!(fs::read(&item.project).unwrap(), expected);
    }
    no_staging(root);
    directory.close().unwrap();
}

#[test]
fn html_video_and_documents_share_the_once_loaded_project_snapshot() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let item = item(root, TITLE, Delivery::Html5, CaptionExport::Soft);
    let before = Project::load(&item.project).unwrap();
    let mut replacement = before.clone();
    replacement.timeline.captions.cues[0].text = "REPLACED AFTER LOAD".into();
    let mut rendered = 0;
    let outcomes = run_with_in_language(
        std::slice::from_ref(&item),
        Language::German,
        &AtomicBool::new(false),
        |_| {},
        |project, job, cancel, progress| {
            assert_eq!(
                project, &before,
                "actual video receives the loaded immutable snapshot"
            );
            assert_eq!(
                job.captions,
                CaptionExport::Off,
                "only the private inner job is Off"
            );
            assert!(
                job.path
                    .parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".ct-html-video-")
            );
            assert_ne!(job.path, item.output);
            // Controlled modification of this test's generated source, never a
            // user file. A second load during packaging would be observable.
            replacement.save(&item.project).unwrap();
            rendered += 1;
            render_stub(project, job, cancel, progress)
        },
    );
    assert_eq!(rendered, 1);
    assert_eq!(outcomes, [Outcome::Completed]);
    let files = archive(&item.output);
    let html = std::str::from_utf8(&files["index.html"]).unwrap();
    assert_html(html);
    assert!(!html.contains("REPLACED AFTER LOAD"));
    assert_eq!(Project::load(&item.project).unwrap(), replacement);
    assert_eq!(files["video.mp4"], vec![0x5a; 1024 * 1024 + 17]);
    no_staging(root);
    directory.close().unwrap();
}
