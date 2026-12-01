use ct_app::image_sequence_import::import_to_folder;
use ct_media::image_sequence::{SequenceError, discover};
use ct_model::{Clip, ClipSource, FrameRate, MediaItem, Project, Time};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

fn images(folder: &Path) {
    std::fs::create_dir_all(folder).unwrap();
    for (i, color) in [[255, 0, 0], [0, 255, 0], [0, 0, 255]].iter().enumerate() {
        let mut bytes = b"P6\n8 4\n255\n".to_vec();
        bytes.extend(color.repeat(32));
        std::fs::write(folder.join(format!("frame{}.ppm", i + 1)), bytes).unwrap();
    }
}

#[test]
fn generated_media_ids_skip_pending_imports_and_unsynchronized_project_ids() {
    let dir = tempfile::tempdir().unwrap();
    images(dir.path());
    let mut library = ct_app::media_library::MediaLibrary::new(&egui::Context::default());
    let pending = library.import([dir.path().join("pending.png")])[0];
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: ct_model::MediaId(100),
        path: dir.path().join("frame1.ppm"),
        name: "Existing".into(),
        info: ct_media::probe(&dir.path().join("frame1.ppm")).unwrap(),
        cursor: None,
        provenance: None,
    });
    let generated = library.reserve_id(&project);
    let later = library.import([dir.path().join("later.png")])[0];
    assert!(generated.0 > 100 && generated != pending);
    assert!(later.0 > generated.0 && later != pending);
}

#[test]
fn cancellation_and_unadopted_results_leave_no_files_and_never_replace_existing_assets() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input");
    images(&input);
    let plan = discover(&input.join("frame1.ppm")).unwrap();
    let output = dir.path().join("assets");
    std::fs::create_dir(&output).unwrap();
    let existing = output.join("sequence.mkv");
    std::fs::write(&existing, b"keep").unwrap();
    let cancel = AtomicBool::new(false);
    let result = import_to_folder(
        &plan,
        FrameRate::FPS_30,
        &output,
        "Frames",
        &cancel,
        |done, _| {
            if done == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(SequenceError::Cancelled)));
    assert_eq!(std::fs::read_dir(&output).unwrap().count(), 1);
    let asset = import_to_folder(
        &plan,
        FrameRate::FPS_30,
        &output,
        "Frames",
        &AtomicBool::new(false),
        |_, _| {},
    )
    .unwrap();
    let path = asset.path.clone();
    assert!(path.exists());
    drop(asset);
    assert!(!path.exists());
    let mut wrong_size = b"P6\n4 4\n255\n".to_vec();
    wrong_size.extend([255, 255, 255].repeat(16));
    std::fs::write(input.join("frame2.ppm"), wrong_size).unwrap();
    assert!(matches!(
        import_to_folder(
            &plan,
            FrameRate::FPS_30,
            &output,
            "Frames",
            &AtomicBool::new(false),
            |_, _| {}
        ),
        Err(SequenceError::Dimensions(_))
    ));
    assert_eq!(
        std::fs::read_dir(&output).unwrap().count(),
        1,
        "failed imports remove staging files"
    );
    assert_eq!(std::fs::read(existing).unwrap(), b"keep");
}

#[test]
fn imported_video_uses_ordinary_package_library_and_relink_paths() {
    use ct_app::asset_library::AssetLibrary;
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("images Кириллица");
    images(&input);
    let plan = discover(&input.join("frame1.ppm")).unwrap();
    let mut asset = import_to_folder(
        &plan,
        FrameRate::FPS_30,
        &dir.path().join("assets"),
        "Frames",
        &AtomicBool::new(false),
        |_, _| {},
    )
    .unwrap();
    let mut project = Project::default();
    project.settings.canvas = [8, 4];
    let id = project.new_media_id();
    project.media.push(MediaItem {
        id,
        path: asset.path.clone(),
        info: asset.info.clone(),
        name: asset.name.clone(),
        cursor: None,
        provenance: None,
    });
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                asset.info.duration,
                ClipSource::Media {
                    media: id,
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(asset.info.duration),
            ),
        )
        .unwrap();
    asset.retain();
    assert_eq!(project.required_version(), 1);
    let gpu = ct_render::headless_device().unwrap();
    for (index, expected) in [[255, 0, 0], [0, 255, 0], [0, 0, 255]].iter().enumerate() {
        let frame = ct_engine::export::render_frame(
            &project,
            FrameRate::FPS_30.time_of_frame(index as i64),
            [8, 4],
            Some(&gpu),
        )
        .unwrap();
        assert_eq!(&frame[(2 * 8 + 4) * 4..(2 * 8 + 4) * 4 + 3], expected);
    }
    let output = dir.path().join("export.mkv");
    let job = ct_engine::export::ExportJob {
        path: output.clone(),
        range: (Time::ZERO, asset.info.duration),
        size: [8, 4],
        frame_rate: FrameRate::FPS_30,
        captions: Default::default(),
        fit: Default::default(),
        chapters: false,
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        kind: ct_engine::export::ExportKind::Video {
            encoder: "ffv1".into(),
            rate: ct_media::RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
            audio: None,
            passes: Default::default(),
            software_fallback: None,
        },
        mark_synthetic: true,
    };
    ct_engine::export::export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let mut decoder = ct_media::VideoDecoder::open(&output, None).unwrap();
    for expected in [[255, 0, 0], [0, 255, 0], [0, 0, 255]] {
        let pixel = decoder.next_frame().unwrap().unwrap().pixel(4, 2);
        assert!(
            pixel[..3]
                .iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 3)
        );
    }
    assert!(decoder.next_frame().unwrap().is_none());
    let packed = dir.path().join("sequence.ctpack");
    ct_app::project_package::pack(&project, &packed, &AtomicBool::new(false), |_| {}).unwrap();
    let unpacked = ct_app::project_package::unpack(
        &packed,
        &dir.path().join("unpacked"),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let restored = Project::load(&unpacked).unwrap();
    assert!(restored.media[0].path.is_file());
    let library = AssetLibrary::new(dir.path().join("library"));
    let entry = library
        .save(
            "Sequence",
            ct_app::asset_library::AssetKind::Composition,
            &project,
        )
        .unwrap();
    let loaded = library.load(&entry.id).unwrap();
    assert!(loaded.media[0].path.is_file());
    let relink = dir.path().join("relinked.mkv");
    std::fs::copy(&asset.path, &relink).unwrap();
    let before = project.timeline.clone();
    project
        .replace_media(
            id,
            relink,
            asset.info.clone(),
            ct_model::media_replacement::CursorPolicy::Remove,
        )
        .unwrap();
    assert_eq!(project.timeline, before);
}
