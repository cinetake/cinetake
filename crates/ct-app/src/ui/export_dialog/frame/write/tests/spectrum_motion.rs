use super::*;

mod fixture {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/spectrum_motion_routes/fixture.rs"
    ));
}

#[test]
fn actual_png_publisher_keeps_grouped_band_geometry_and_motion_exposure() {
    use ct_model::annotation::SpectrumBandCount;
    use fixture::{FailureArtifacts, Fixture, SIZE, assert_row, ms, set_bands};
    let fixture = Fixture::new();
    let source_bytes = std::fs::read(&fixture.path).unwrap();
    let mut project = fixture.project(SpectrumBandCount::ThirtyTwo);
    for bands in SpectrumBandCount::ALL {
        set_bands(&mut project, bands);
        let before = project.clone();
        let directory = FailureArtifacts::new("cinetake-spectrum-png-");
        let path = directory.path().join("combined.png");
        let task = || FrameTask {
            project: project.clone(),
            project_path: None,
            time: ms(1000),
            size: SIZE,
            path: path.clone(),
        };
        task().write(&AtomicBool::new(false)).unwrap();
        let pixels = image::open(&path).unwrap().into_rgba8();
        assert_eq!(pixels.dimensions(), (320, 120));
        assert_row(pixels.as_raw(), bands, 0, true);
        let protected = std::fs::read(&path).unwrap();
        assert!(task().write(&AtomicBool::new(false)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), protected);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
        assert_eq!(project, before);
        directory.close().unwrap();
    }
    assert_eq!(std::fs::read(&fixture.path).unwrap(), source_bytes);
}
