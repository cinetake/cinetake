use super::*;

#[test]
fn mixed_native_queue_keeps_captured_language_literal_clocks_and_original_video() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let items = [
        item(root, "before", Delivery::File, CaptionExport::Off),
        item(root, TITLE, Delivery::Html5, CaptionExport::Soft),
        item(root, "after", Delivery::File, CaptionExport::Off),
    ];
    let source_bytes: Vec<_> = items
        .iter()
        .map(|item| fs::read(&item.project).unwrap())
        .collect();
    let mut events = Vec::new();
    let outcomes = run_in_language(&items, Language::German, &AtomicBool::new(false), |event| {
        if let Event::Progress { index, .. } = &event {
            assert!(
                !items[*index].output.exists(),
                "publication must follow all progress"
            );
        }
        events.push(event);
    });
    assert_eq!(
        outcomes,
        [Outcome::Completed, Outcome::Completed, Outcome::Completed]
    );
    let started: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Started { index } => Some(*index),
            _ => None,
        })
        .collect();
    assert_eq!(started, [0, 1, 2]);
    let notices: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::CaptionAnimationOmitted { index } => Some(*index),
            _ => None,
        })
        .collect();
    assert_eq!(
        notices,
        [1],
        "descriptive HTML Soft job retains the animation notice"
    );
    let phases: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Progress { index: 1, progress } => Some(match progress {
                DeliveryProgress::Rendering(_) => 0,
                DeliveryProgress::Packaging {
                    completed_bytes,
                    total_bytes,
                } => {
                    assert!(completed_bytes <= total_bytes);
                    1
                }
                DeliveryProgress::Publishing => 2,
            }),
            _ => None,
        })
        .collect();
    assert!(phases.contains(&0) && phases.contains(&1) && phases.contains(&2));
    assert!(phases.windows(2).all(|pair| pair[0] <= pair[1]));
    let files = archive(&items[1].output);
    assert_html(std::str::from_utf8(&files["index.html"]).unwrap());
    let video = root.join("inspected-video.mp4");
    fs::write(&video, &files["video.mp4"]).unwrap();
    let metadata = std::process::Command::new(crate::ffmpeg_tools::tool("ffprobe"))
        .args(["-v", "error", "-show_streams", "-of", "json"])
        .arg(&video)
        .output()
        .unwrap();
    assert!(
        metadata.status.success(),
        "{}",
        String::from_utf8_lossy(&metadata.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&metadata.stdout).unwrap();
    let streams = metadata["streams"].as_array().unwrap();
    assert_eq!(
        streams
            .iter()
            .filter(|s| s["codec_type"] == "video")
            .count(),
        1
    );
    assert!(streams.iter().all(|s| s["codec_type"] != "subtitle"));

    let mut actual = ct_media::VideoDecoder::open(&video, None).unwrap();
    let mut before = ct_media::VideoDecoder::open(&items[0].output, None).unwrap();
    let mut after = ct_media::VideoDecoder::open(&items[2].output, None).unwrap();
    let mut count = 0;
    let mut centers = Vec::new();
    while let Some(frame) = actual.next_frame().unwrap() {
        let a = before
            .next_frame()
            .unwrap()
            .expect("same ordinary prefix count");
        let b = after
            .next_frame()
            .unwrap()
            .expect("same ordinary suffix count");
        assert_eq!([frame.width, frame.height], [96, 64]);
        assert_eq!(frame.pts, Time::from_millis(count * 100));
        assert_eq!(frame.pts, a.pts);
        assert_eq!(frame.pts, b.pts);
        assert!(
            frame.rgba == a.rgba && frame.rgba == b.rgba,
            "plain media parity at frame {count}"
        );
        centers.push(frame.pixel(48, 32));
        count += 1;
    }
    assert_eq!(count, 12);
    assert!(before.next_frame().unwrap().is_none() && after.next_frame().unwrap().is_none());
    assert_ne!(centers[0], centers[4], "retimed group must be visible");
    assert_ne!(centers[4], centers[9], "frozen group must be visible");
    drop((actual, before, after));
    for (item, expected) in items.iter().zip(source_bytes) {
        assert_eq!(fs::read(&item.project).unwrap(), expected);
    }
    no_staging(root);
    directory.close().unwrap();
}
