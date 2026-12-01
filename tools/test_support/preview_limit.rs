//! Small silent generated video; callers exclusively own the new destination.
use ct_media::{MediaWriter, RateControl, VideoSettings, WriterOptions};
use ct_model::{FrameRate, MediaInfo};
use std::path::Path;

pub const SIZE: [u32; 2] = [1536, 64];

pub fn write(path: &Path, size: [u32; 2]) -> MediaInfo {
    assert!(!path.exists());
    assert!(matches!(size, [1536, 64] | [64, 1536]));
    let video = VideoSettings {
        encoder: "ffv1".into(),
        width: size[0],
        height: size[1],
        frame_rate: FrameRate::new(4, 1),
        rate: RateControl::Quality(0),
        keyframe_interval: Some(1),
        preset: None,
    };
    let mut writer = MediaWriter::create_with_options(
        path,
        Some(&video),
        None,
        &[],
        None,
        &WriterOptions {
            preserve_alpha: true,
            ..Default::default()
        },
    )
    .unwrap();
    let mut rgba = vec![0; (size[0] * size[1] * 4) as usize];
    for y in 0..size[1] {
        for x in 0..size[0] {
            let pixel = if (1000..1100).contains(&x) {
                let value = if x % 2 == 0 { 0 } else { 255 };
                [value, value, value, 255]
            } else if x < size[0] / 2 {
                [32, 192, 64, 255]
            } else {
                [192, 48, 32, 255]
            };
            let offset = ((y * size[0] + x) * 4) as usize;
            rgba[offset..offset + 4].copy_from_slice(&pixel);
        }
    }
    for _ in 0..4 {
        writer.write_video(&rgba, size[0], size[1]).unwrap();
    }
    writer.finish().unwrap();
    let info = ct_media::probe(path).unwrap();
    assert!(
        info.audio.is_empty(),
        "no device may be opened by Preview::open"
    );
    info
}
