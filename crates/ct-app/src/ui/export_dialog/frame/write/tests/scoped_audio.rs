//! Real PNG staging/readback against independent local-source reference pixels.
use super::*;

// The shared fixture also supplies runtime/encoded tests outside this binary.
#[allow(dead_code)]
#[path = "../../../../../../../ct-engine/tests/audio_scoped_visual/mod.rs"]
mod fixture;

#[test]
fn actual_png_writer_preserves_local_sources_captured_time_and_owned_files() {
    let case = fixture::Case::new(false);
    let directory = tempfile::tempdir().unwrap();
    let gpu = ct_render::headless_device().unwrap();
    let mut frames = Vec::new();
    for (index, at) in [Time::from_millis(1_300), Time::from_millis(1_600)]
        .into_iter()
        .enumerate()
    {
        let path = directory.path().join(format!("scoped-{index}.png"));
        let reference = fixture::expected(&case, at, &gpu);
        fixture::assert_cells(&reference);
        FrameTask {
            project: case.project.clone(),
            project_path: None,
            time: at,
            size: fixture::Case::SIZE,
            path: path.clone(),
        }
        .write(&AtomicBool::new(false))
        .unwrap();
        let png = image::open(&path).unwrap().into_rgba8();
        assert_eq!(png.dimensions(), (480, 360));
        fixture::same(png.as_raw(), &reference, "actual scoped PNG encoding");
        frames.push(png);
        assert_eq!(
            std::fs::read_dir(directory.path()).unwrap().count(),
            index + 1
        );
    }
    assert_ne!(
        frames[0], frames[1],
        "captured time must change the local frequency geometry"
    );
    let protected = directory.path().join("protected.png");
    std::fs::write(&protected, b"existing PNG bytes").unwrap();
    assert!(
        FrameTask {
            project: case.project.clone(),
            project_path: None,
            time: Time::from_millis(1_300),
            size: fixture::Case::SIZE,
            path: protected.clone(),
        }
        .write(&AtomicBool::new(false))
        .is_err()
    );
    assert_eq!(std::fs::read(&protected).unwrap(), b"existing PNG bytes");
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 3);
    case.finish();
}
