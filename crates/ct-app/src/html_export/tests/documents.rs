use super::*;

#[test]
fn canonical_source_clock_escapes_labels_and_captures_language() {
    let directory = tempfile::tempdir().unwrap();
    let project = fixture::project();
    let english = fixture::job(&project, directory.path());
    let html = document::build(&project, &english).unwrap().html;
    assert!(html.contains("data-start=\"0.5\" data-end=\"1\""));
    assert!(html.contains("data-start=\"1\" data-end=\"1.5\""));
    assert!(
        html.contains("Root &lt;/script&gt; &#39;β&#39; · Nested &lt;tag&gt; &amp; &quot;α&quot;")
    );
    assert!(html.contains("Lesson &lt;/title&gt; &amp; &quot;quoted&quot;"));
    assert!(html.contains(">Chapter 2</button>"));
    assert!(!html.contains("Excluded"));
    assert!(!html.contains("</script> 'β'"));
    assert_eq!(html.matches("data-start=").count(), 2);
    assert_eq!(html.matches("<script ").count(), 1);
    let german = build_job(
        &project,
        &fixture::options(),
        directory.path().join("de.zip"),
        "Deutsch",
        Language::German,
    )
    .unwrap();
    let de = document::build(&project, &german).unwrap().html;
    assert!(de.contains("<html lang=\"de\">"));
    assert!(de.contains(">Kapitel 2</button>"));
    assert!(!de.contains(">Chapter 2</button>"));
    assert_eq!(document::build(&project, &english).unwrap().html, html);
    assert!(!archive::SCRIPT.contains(".play("));
    assert!(!archive::SCRIPT.contains("innerHTML"));
    assert!(!archive::SCRIPT.contains("fetch("));
}

#[test]
fn disabled_or_empty_toc_has_no_empty_navigation_and_no_synthetic_zero() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = fixture::project();
    let mut options = fixture::options();
    options.chapters = false;
    let job = build_job(
        &project,
        &options,
        directory.path().join("off.zip"),
        "Off",
        Language::English,
    )
    .unwrap();
    assert!(!job.video.chapters);
    let html = document::build(&project, &job).unwrap().html;
    assert!(!html.contains("<nav"));
    assert!(!html.contains("data-start"));
    project.timeline.markers.clear();
    project.timeline.tracks.clear();
    options.chapters = true;
    let job = build_job(
        &project,
        &options,
        directory.path().join("empty.zip"),
        "Empty",
        Language::English,
    )
    .unwrap();
    let html = document::build(&project, &job).unwrap().html;
    assert!(!html.contains("<nav"));
    assert!(html.contains("src=\"video.mp4\""));
}

#[test]
fn profile_and_metadata_rejections_create_no_staging() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = fixture::project();
    let path = directory.path().join("rejected.zip");
    let mut options = fixture::options();
    options.captions = CaptionExport::Ass;
    assert!(matches!(
        build_job(&project, &options, path.clone(), "T", Language::English),
        Err(HtmlError::UnsupportedProfile)
    ));
    for encoding in [
        (Container::Matroska, Some(VideoCodec::H264), None),
        (Container::Mp4, Some(VideoCodec::Hevc), None),
        (
            Container::Mp4,
            Some(VideoCodec::H264),
            Some(AudioCodec::Mp3),
        ),
        (Container::Mp4, None, Some(AudioCodec::Aac)),
    ] {
        let mut options = fixture::options();
        (
            options.custom.container,
            options.custom.video,
            options.custom.audio,
        ) = encoding;
        assert!(matches!(
            build_job(&project, &options, path.clone(), "T", Language::English),
            Err(HtmlError::UnsupportedProfile)
        ));
    }
    assert!(matches!(
        build_job(
            &project,
            &fixture::options(),
            path.clone(),
            &"t".repeat(MAX_TITLE_BYTES + 1),
            Language::English
        ),
        Err(HtmlError::MetadataLimit)
    ));
    project.timeline.markers[0].label = "m".repeat(MAX_MARKER_BYTES + 1);
    assert!(matches!(
        build_job(&project, &fixture::options(), path, "T", Language::English),
        Err(HtmlError::MetadataLimit)
    ));
    assert!(fixture::names(directory.path()).is_empty());
}

#[test]
fn escaped_document_bound_and_raw_point_bound_are_independent() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = fixture::project();
    project.timeline.markers[0].label = "&".repeat(MAX_MARKER_BYTES - 256);
    let job = fixture::job(&project, directory.path());
    assert!(matches!(
        document::build(&project, &job),
        Err(HtmlError::MetadataLimit)
    ));
    let mut template = project.timeline.markers[0].clone();
    template.label.clear();
    project.timeline.markers = (0..MAX_MARKERS)
        .map(|index| {
            let mut marker = template.clone();
            marker.id = ct_model::timeline::MarkerId(index as u64);
            marker.time = ct_model::Time(index as i64);
            marker.label.clear();
            marker
        })
        .collect();
    // The child contributes two additional points even though their clocks differ.
    assert!(matches!(
        document::admit(&project.timeline),
        Err(HtmlError::MetadataLimit)
    ));
    assert!(fixture::names(directory.path()).is_empty());
}
