use super::*;

#[test]
fn soft_package_has_literal_nested_cues_and_matches_off_video_with_positive_burn_control() {
    let directory = tempfile::tempdir().unwrap();
    let project = caption_project();
    let before = serde_json::to_vec(&project).unwrap();
    let soft = directory.path().join("soft");
    let contents = package(&soft, Language::English);
    fixture::assert_document(
        std::str::from_utf8(&contents["index.html"]).unwrap(),
        &expected_range(),
    );
    fixture::assert_no_subtitle(&soft.join("video.mp4"));
    let mut options = caption_options();
    options.captions = CaptionExport::Off;
    let off_path = directory.path().join("off.mp4");
    let off = export_presets::build_job(&project, &options, off_path.clone()).unwrap();
    export_presets::export_new_file(&project, &off, &AtomicBool::new(false), |_| {}).unwrap();
    options.captions = CaptionExport::BurnIn;
    let burn_path = directory.path().join("burn.mp4");
    let burn = export_presets::build_job(&project, &options, burn_path.clone()).unwrap();
    export_presets::export_new_file(&project, &burn, &AtomicBool::new(false), |_| {}).unwrap();
    let mut actual = VideoDecoder::open(&soft.join("video.mp4"), None).unwrap();
    let mut ordinary = VideoDecoder::open(&off_path, None).unwrap();
    let mut count = 0;
    while let Some(frame) = actual.next_frame().unwrap() {
        let reference = ordinary
            .next_frame()
            .unwrap()
            .expect("ordinary frame count");
        assert_eq!(
            (frame.width, frame.height, frame.pts),
            (320, 180, reference.pts)
        );
        assert!(
            frame.rgba == reference.rgba,
            "Soft video has caption-free original pixels at frame {count}"
        );
        count += 1;
    }
    assert_eq!(
        count, 36,
        "three output seconds at12fps, not the project's29.97fps"
    );
    assert!(ordinary.next_frame().unwrap().is_none());
    let mut off = VideoDecoder::open(&off_path, None).unwrap();
    let mut burn = VideoDecoder::open(&burn_path, None).unwrap();
    let at = ms(250); // Root .75s: the literal ROOT cue is active, before the child.
    let plain = off.frame_at(at).unwrap().unwrap();
    let painted = burn.frame_at(at).unwrap().unwrap();
    let mut positive = 0;
    for y in 90..175 {
        for x in 20..300 {
            let i = (y * 320 + x) * 4;
            if painted.rgba[i..i + 3].iter().all(|v| *v > 180)
                && plain.rgba[i..i + 3].iter().all(|v| *v < 160)
            {
                positive += 1;
            }
        }
    }
    assert!(
        positive > 20,
        "Burn In control contains actual caption pixels: {positive}"
    );
    assert_eq!(serde_json::to_vec(&project).unwrap(), before);
    drop((actual, ordinary, off, burn));
    directory.close().unwrap();
}
