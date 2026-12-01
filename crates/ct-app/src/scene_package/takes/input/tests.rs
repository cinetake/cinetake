use super::*;

#[test]
fn finite_guard_rejects_actual_model_infinities_instead_of_json_null() {
    let cancel = AtomicBool::new(false);
    let mut project = Project::default();
    project.settings.watermark = Some(ct_model::project::Watermark::default());
    finite::check(&project, &cancel).unwrap();
    for value in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
        project.settings.watermark.as_mut().unwrap().size = value;
        assert!(finite::check(&project, &cancel).is_err());
    }
    project.settings.watermark.as_mut().unwrap().size = 0.25;
    finite::check(&project, &cancel).unwrap();
    cancel.store(true, Ordering::Release);
    assert_eq!(
        finite::check(&project, &cancel).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
}

#[cfg(windows)]
#[test]
fn actual_saved_take_resolves_relative_resources_retains_clocks_and_blocks_replacement() {
    use ct_model::{
        Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Speed, Time, VideoStreamInfo,
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("take.ctproj");
    let media_path = directory.path().join("media/never-opened.mkv");
    let cursor_path = directory.path().join("media/never-opened.cursor.json");
    let mut original = Project::default();
    original.media.push(MediaItem {
        id: MediaId(1),
        path: media_path.clone(),
        name: "Metadata only".into(),
        info: MediaInfo {
            duration: Time::from_millis(10_000),
            container: "matroska".into(),
            video: vec![VideoStreamInfo {
                index: 2,
                width: 64,
                height: 48,
                frame_rate: Some(FrameRate::FPS_30),
                codec: "generated".into(),
                pixel_format: "rgba".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![],
            file_size: 123,
            is_still_image: false,
        },
        cursor: Some(cursor_path.clone()),
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2_000),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(2),
            audio_stream: None,
        },
        Time::from_millis(1_250),
        Some(Time::from_millis(10_000)),
    );
    clip.speed = Speed::from_ppm(2_000_000);
    let id = original.timeline.insert_clip(0, clip).unwrap();
    original.save(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    let wire: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(Path::new(wire["media"][0]["path"].as_str().unwrap()).is_relative());
    let cancel = AtomicBool::new(false);
    let retained = RetainedProject::open(&path, &cancel).unwrap();
    assert_eq!(retained.project().media[0].path, media_path);
    assert_eq!(retained.project().media[0].cursor, Some(cursor_path));
    let actual = retained.project().timeline.clip(id).unwrap();
    assert_eq!(actual.source_in, Time::from_millis(1_250));
    assert_eq!(actual.duration, Time::from_millis(2_000));
    assert_eq!(actual.speed, Speed::from_ppm(2_000_000));
    retained.verify(&cancel).unwrap();
    assert!(
        !media_path.exists(),
        "the loader never opened or created project media"
    );
    assert!(fs::OpenOptions::new().write(true).open(&path).is_err());
    assert!(fs::rename(&path, directory.path().join("old.ctproj")).is_err());
    let mut edited = original.clone();
    edited.settings.canvas = [160, 90];
    assert!(
        edited.save(&path).is_err(),
        "atomic replacement refuses while review owns the input"
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    retained.verify(&cancel).unwrap();
    cancel.store(true, Ordering::Release);
    assert_eq!(
        retained.verify(&cancel).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    cancel.store(false, Ordering::Release);
    drop(retained);
    edited.save(&path).unwrap();
    let fresh = RetainedProject::open(&path, &cancel).unwrap();
    assert_eq!(fresh.project().settings.canvas, [160, 90]);
    fresh.verify(&cancel).unwrap();
}

#[cfg(windows)]
#[test]
fn bounded_input_refuses_oversize_invalid_utf8_and_nonfinite_number_without_writes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("take.ctproj");
    let cancel = AtomicBool::new(true);
    assert_eq!(
        RetainedProject::open(&path, &cancel).err().unwrap().kind(),
        io::ErrorKind::Interrupted
    );
    assert!(!path.exists());
    cancel.store(false, Ordering::Release);
    File::create(&path).unwrap().set_len(MAX_BYTES + 1).unwrap();
    assert!(RetainedProject::open(&path, &cancel).is_err());
    assert_eq!(fs::metadata(&path).unwrap().len(), MAX_BYTES + 1);
    fs::write(&path, [0xff]).unwrap();
    assert!(RetainedProject::open(&path, &cancel).is_err());
    assert_eq!(fs::read(&path).unwrap(), [0xff]);
    let mut project = Project::default();
    project.settings.watermark = Some(ct_model::project::Watermark::default());
    let mut wire = serde_json::to_value(project).unwrap();
    wire["settings"]["watermark"]["size"] = serde_json::json!(1e100);
    let bytes = serde_json::to_vec(&wire).unwrap();
    fs::write(&path, &bytes).unwrap();
    assert!(RetainedProject::open(&path, &cancel).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
}
