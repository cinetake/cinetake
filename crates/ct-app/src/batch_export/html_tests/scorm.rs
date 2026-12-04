use super::*;

#[test]
fn mixed_scorm_html_file_queue_publishes_distinct_profiles_and_preserves_sources() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let items = [
        item(root, "scorm", Delivery::Scorm12, CaptionExport::Soft),
        item(root, "html", Delivery::Html5, CaptionExport::Soft),
        item(root, "file", Delivery::File, CaptionExport::Off),
    ];
    let originals: Vec<_> = items
        .iter()
        .map(|item| fs::read(&item.project).unwrap())
        .collect();
    assert_eq!(
        run_in_language(&items, Language::English, &AtomicBool::new(false), |_| {}),
        [Outcome::Completed, Outcome::Completed, Outcome::Completed]
    );
    let mut zip = zip::ZipArchive::new(fs::File::open(&items[0].output).unwrap()).unwrap();
    // Nine Preview members plus the root control files once the slot is filled.
    assert_eq!(
        zip.len(),
        9 + crate::html_export::scorm_controls::INSTALLED.map_or(0, |_| 3)
    );
    let mut manifest = String::new();
    zip.by_name("imsmanifest.xml")
        .unwrap()
        .read_to_string(&mut manifest)
        .unwrap();
    assert!(manifest.contains("adlcp:scormtype=\"sco\" href=\"index.html\""));
    let mut html = String::new();
    zip.by_name("index.html")
        .unwrap()
        .read_to_string(&mut html)
        .unwrap();
    assert!(html.contains("id=\"scorm-panel\""));
    assert!(!html.contains("Answers remain in this browser tab."));
    let mut video = Vec::new();
    zip.by_name("video.mp4")
        .unwrap()
        .read_to_end(&mut video)
        .unwrap();
    fs::write(root.join("scorm-video.mp4"), video).unwrap();
    let info = ct_media::probe(&root.join("scorm-video.mp4")).unwrap();
    assert_eq!([info.video[0].width, info.video[0].height], [96, 64]);
    assert!(!archive(&items[1].output).contains_key("imsmanifest.xml"));
    assert!(!ct_media::probe(&items[2].output).unwrap().video.is_empty());
    for (item, original) in items.iter().zip(originals) {
        assert_eq!(fs::read(&item.project).unwrap(), original);
    }
    let protected: Vec<_> = items
        .iter()
        .map(|item| fs::read(&item.output).unwrap())
        .collect();
    let outcomes = run_in_language(&items, Language::English, &AtomicBool::new(false), |_| {});
    assert!(
        outcomes
            .iter()
            .all(|outcome| matches!(outcome, Outcome::Failed(_)))
    );
    for (item, bytes) in items.iter().zip(protected) {
        assert_eq!(fs::read(&item.output).unwrap(), bytes);
    }
    no_staging(root);
}
