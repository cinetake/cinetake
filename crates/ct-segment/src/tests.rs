//! Interface checks run everywhere. The model itself is not part of the repository
//! (GPL-3.0 weights, 15 MB): set `CT_RVM_MODEL` to the pinned
//! `rvm_mobilenetv3_fp32.onnx` and run the ignored tests to check real inference.
use super::*;

#[test]
fn ratios_follow_the_publishers_guidance() {
    assert_eq!(downsample_ratio(512, 512), 1.0);
    assert_eq!(downsample_ratio(320, 240), 1.0);
    assert_eq!(downsample_ratio(1280, 720), 0.375);
    assert_eq!(downsample_ratio(720, 1280), 0.375);
    assert_eq!(downsample_ratio(1920, 1080), 0.25);
    assert_eq!(downsample_ratio(3840, 2160), 0.125);
}

#[test]
fn unusable_sizes_and_models_are_refused() {
    for (w, h) in [(0, 0), (8, 720), (1280, 8), (MAX_EDGE + 1, 720)] {
        assert!(
            matches!(Rvm::new(b"", w, h), Err(SegmentError::Size { .. })),
            "{w}x{h}"
        );
    }
    assert!(matches!(
        Rvm::new(b"not an onnx file", 64, 64),
        Err(SegmentError::Model(_))
    ));
}

fn model() -> Option<Vec<u8>> {
    let path = std::env::var_os("CT_RVM_MODEL")?;
    Some(std::fs::read(path).expect("CT_RVM_MODEL names a readable file"))
}

/// A grey picture with a lighter upright ellipse, moving a little per frame.
fn picture(w: u32, h: u32, frame: u32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    let (cx, cy) = (w as f32 * (0.45 + 0.01 * frame as f32), h as f32 * 0.55);
    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 - cx) / (w as f32 * 0.18);
            let dy = (y as f32 - cy) / (h as f32 * 0.35);
            let v = if dx * dx + dy * dy < 1.0 { 200 } else { 60 };
            rgba.extend_from_slice(&[v, v - 20, v - 40, 255]);
        }
    }
    rgba
}

#[test]
#[ignore = "needs CT_RVM_MODEL"]
fn the_pinned_model_runs_with_its_state() {
    let model = model().expect("CT_RVM_MODEL");
    let (w, h) = (320, 180);
    let mut rvm = Rvm::new(&model, w, h).unwrap();
    assert_eq!(rvm.size(), (w, h));
    let first = rvm.alpha(&picture(w, h, 0)).unwrap();
    assert_eq!(first.len(), (w * h) as usize);
    let second = rvm.alpha(&picture(w, h, 1)).unwrap();
    // Starting again repeats the first result exactly.
    rvm.reset();
    assert_eq!(rvm.alpha(&picture(w, h, 0)).unwrap(), first);
    // A second model gives the same sequence.
    let mut other = Rvm::new(&model, w, h).unwrap();
    assert_eq!(other.alpha(&picture(w, h, 0)).unwrap(), first);
    assert_eq!(other.alpha(&picture(w, h, 1)).unwrap(), second);
    assert!(matches!(
        rvm.alpha(&picture(w, h - 1, 0)),
        Err(SegmentError::Pixels { .. })
    ));
}

#[test]
#[ignore = "needs CT_RVM_MODEL"]
fn the_pinned_model_builds_for_common_video_sizes() {
    let model = model().expect("CT_RVM_MODEL");
    for (w, h) in [(1280, 720), (720, 1280), (640, 480), (1920, 1080)] {
        let mut rvm = Rvm::new(&model, w, h).unwrap_or_else(|e| panic!("{w}x{h}: {e}"));
        let alpha = rvm.alpha(&picture(w, h, 0)).unwrap();
        assert_eq!(alpha.len(), (w * h) as usize, "{w}x{h}");
    }
}
