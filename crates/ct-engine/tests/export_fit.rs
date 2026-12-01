use ct_engine::export::{OutputFit, fit_scene};
use ct_render::{Affine2, Layer, LayerContent, Scene};

#[test]
fn fit_keeps_uniform_geometry_and_centres_letterboxing_or_crop() {
    let scene = Scene {
        size: [1920, 1080],
        background: [0.1, 0.2, 0.3, 1.0],
        layers: vec![Layer::new(
            LayerContent::Solid([1.0; 4]),
            Affine2::rect([960.0, 540.0], [100.0, 100.0], 0.0),
        )],
    };
    let contained = fit_scene(scene.clone(), [1080, 1920], OutputFit::Contain);
    assert_eq!(contained.size, [1080, 1920]);
    let layer = &contained.layers[0];
    assert!((layer.transform.a / layer.transform.d - 1920.0 / 1080.0).abs() < 0.002);
    assert!(layer.transform.ty > 650.0);
    let covered = fit_scene(scene.clone(), [1080, 1920], OutputFit::Cover);
    assert!(covered.layers[0].transform.tx < -1000.0);
    let stretched = fit_scene(scene, [1080, 1920], OutputFit::Stretch);
    assert!(stretched.layers[0].transform.a < stretched.layers[0].transform.d);
}

#[test]
fn invalid_explicit_gif_mux_preserves_destination_without_creating_staging_files() {
    use ct_engine::export::{ExportJob, ExportKind, export};
    use ct_model::{FrameRate, Project, Time};
    use std::sync::atomic::AtomicBool;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("invalid-gif-{stamp}"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("existing.mp4");
    std::fs::write(&path, b"keep previous output").unwrap();
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, Time::from_seconds(1.0)),
        size: [32, 32],
        frame_rate: FrameRate::FPS_30,
        kind: ExportKind::Gif,
        chapters: false,
        mux: Default::default(),
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    let error = export(
        &Project::default(),
        &job,
        None,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("GIF container"), "{error}");
    assert_eq!(std::fs::read(path).unwrap(), b"keep previous output");
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 1);
}
