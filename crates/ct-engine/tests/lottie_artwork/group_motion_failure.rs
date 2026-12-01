use super::*;
use ct_engine::export::{ExportError, ExportJob, ExportKind, OutputFit, PassMode, export};
use ct_model::lottie::LottieTransformGroup;
use std::sync::atomic::AtomicBool;

struct Directory {
    root: std::path::PathBuf,
    path: std::path::PathBuf,
}
impl Directory {
    fn new() -> Self {
        let root = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = root.join(format!(
            "lottie-group-failure-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir(&path).unwrap();
        Self { root, path }
    }
    fn path(&self) -> &std::path::Path {
        &self.path
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        assert_eq!(self.path.parent(), Some(self.root.as_path()));
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn actual_group_sample_failure_is_frame_local_nested_and_never_publishes_encoded_prefix() {
    let gpu = headless_device().expect("GPU or software adapter");
    let mut art = artwork();
    art.layers[0].shapes[0].transform = [1_000_000.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    art.layers[0].transform_groups.push(LottieTransformGroup {
        first_shape: 0,
        end_shape: 1,
        transform: LottieTransform {
            scale: LottieTrack::Keyframes(vec![
                LottieKey {
                    frame: 10.0,
                    value: [100.0, 100.0],
                    easing: LottieEase::Hold,
                },
                LottieKey {
                    frame: 12.0,
                    value: [100.0001, 100.0],
                    easing: LottieEase::Hold,
                },
            ]),
            ..Default::default()
        },
    });
    art.validate().unwrap();
    let mut leaf = Clip::new(
        Time::ZERO,
        Time::from_millis(800),
        ClipSource::Lottie(Arc::new(art)),
        Time::from_millis(400),
        Some(Time::from_millis(2000)),
    );
    leaf.speed = ct_model::Speed::from_factor(2.0);
    let mut child = ct_model::Timeline::default();
    child.add_track(0);
    child.insert_clip(0, leaf).unwrap();
    let mut project = Project::default();
    project.settings.canvas = [32, 24];
    project.settings.background = [0, 0, 0, 255];
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(1000),
                Time::from_millis(800),
                ClipSource::Group(Box::new(ct_model::Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(800)),
            ),
        )
        .unwrap();
    let original = project.clone();
    let early = Time::from_millis(1000);
    let late = Time::from_millis(1200);
    let mut cache = SceneCache::new();
    let first = build_scene(&project, early, 1.0, &mut cache, |_| {
        panic!("embedded artwork")
    });
    assert!(cache.lottie_sample_error().is_none());
    assert_eq!(first.layers.len(), 1);
    let pixels = render_frame(&project, early, [32, 24], Some(&gpu)).unwrap();
    let at = (12 * 32 + 14) * 4;
    assert_eq!(
        &pixels[at..at + 4],
        &[255, 0, 0, 255],
        "actual valid sampled prefix visibly renders"
    );
    build_scene(&project, late, 1.0, &mut cache, |_| {
        panic!("embedded artwork")
    });
    assert_eq!(
        cache.lottie_sample_error().unwrap().source_frame,
        12,
        "nested trim/2x source frame, not outer time"
    );
    assert!(
        matches!(render_frame(&project,late,[32,24],Some(&gpu)),Err(ExportError::LottieSample(error)) if error.source_frame==12)
    );
    build_scene(&project, early, 1.0, &mut cache, |_| {
        panic!("embedded artwork")
    });
    assert!(
        cache.lottie_sample_error().is_none(),
        "rewind clears failure even on valid cached image"
    );
    build_scene(&project, late, 1.0, &mut cache, |_| {
        panic!("embedded artwork")
    });
    assert!(cache.lottie_sample_error().is_some());
    let mut hidden = project.clone();
    hidden.timeline.tracks[0].hidden = true;
    build_scene(&hidden, late, 1.0, &mut cache, |_| {
        panic!("embedded artwork")
    });
    assert!(
        cache.lottie_sample_error().is_none(),
        "inactive group cannot carry an old failure"
    );
    let mut retired = project.clone();
    retired.timeline.tracks[0].clips.clear();
    build_scene(&retired, late, 1.0, &mut cache, |_| {
        panic!("embedded artwork")
    });
    assert!(cache.lottie_sample_error().is_none());
    build_scene(&project, early, 1.0, &mut cache, |_| {
        panic!("embedded artwork")
    });
    assert!(cache.lottie_sample_error().is_none());
    let directory = Directory::new();
    let source = directory.path().join("owned-source.ctproj");
    project.save(&source).unwrap();
    let source_bytes = std::fs::read(&source).unwrap();
    let destination = directory.path().join("protected.mkv");
    std::fs::write(&destination, b"retained destination sentinel").unwrap();
    let job = ExportJob {
        path: destination.clone(),
        range: (early, Time::from_millis(1800)),
        size: [32, 24],
        frame_rate: FrameRate::new(10, 1),
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        fit: OutputFit::Contain,
        captions: Default::default(),
        chapters: false,
        kind: ExportKind::Video {
            encoder: "libx264".into(),
            rate: ct_media::RateControl::Quality(0),
            preset: Some("veryfast".into()),
            keyframe_interval: Some(10),
            audio: None,
            passes: PassMode::Single,
            software_fallback: None,
        },
        mark_synthetic: true,
    };
    let mut done = 0;
    let result = export(
        &project,
        &job,
        Some(&gpu),
        &AtomicBool::new(false),
        |progress| done = progress.done,
    );
    assert!(
        matches!(result,Err(ExportError::LottieSample(error)) if error.source_frame==12),
        "{result:?}"
    );
    assert_eq!(
        done, 2,
        "two successful real export-frame submissions precede the exact late source failure"
    );
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        b"retained destination sentinel"
    );
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        std::fs::read_dir(directory.path()).unwrap().count(),
        2,
        "no staging prefix/statistics publication"
    );
    assert_eq!(project, original);
}
