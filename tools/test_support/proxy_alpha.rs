//! Generated RGBA and optional PCM only; callers own the new destination directory.
use std::path::Path;

use ct_media::{AudioSettings, MediaWriter, RateControl, VideoSettings, WriterOptions};
use ct_model::{FrameRate, MediaInfo};

pub const SIZE: [u32; 2] = [2560, 1440];

pub fn write(path: &Path, audio: bool) -> MediaInfo {
    assert!(!path.exists(), "generated destination must be new");
    let video = VideoSettings {
        encoder: "ffv1".into(),
        width: SIZE[0],
        height: SIZE[1],
        frame_rate: FrameRate::new(4, 1),
        rate: RateControl::Quality(0),
        keyframe_interval: Some(1),
        preset: None,
    };
    let audio = audio.then_some(AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: None,
    });
    let mut writer = MediaWriter::create_with_options(
        path,
        Some(&video),
        audio.as_ref(),
        &[],
        None,
        &WriterOptions {
            preserve_alpha: true,
            ..Default::default()
        },
    )
    .unwrap();
    let mut rgba = vec![0; (SIZE[0] * SIZE[1] * 4) as usize];
    for frame in 0..4 {
        let changing = [
            [64, 192, 128, 128],
            [96, 160, 224, 128],
            [128, 96, 192, 128],
            [192, 64, 160, 128],
        ][frame];
        for y in 0..SIZE[1] {
            for x in 0..SIZE[0] {
                let pixel = match x / 640 {
                    0 => [255, 0, 255, 0], // Poisoned hidden RGB must never bleed.
                    1 => [240, 80, 40, 64],
                    2 => changing,
                    _ if (2048..2304).contains(&x) && (768..1024).contains(&y) => {
                        let value = if x % 2 == 0 { 0 } else { 255 };
                        [value, value, value, 255]
                    }
                    _ => [32, 224, 96, 255],
                };
                let offset = ((y * SIZE[0] + x) * 4) as usize;
                rgba[offset..offset + 4].copy_from_slice(&pixel);
            }
        }
        writer.write_video(&rgba, SIZE[0], SIZE[1]).unwrap();
        if audio.is_some() {
            let mut pcm = Vec::with_capacity(24_000);
            for sample in frame * 12_000..(frame + 1) * 12_000 {
                pcm.push(if sample % 48 < 24 { 0.25 } else { -0.25 });
                pcm.push(if sample % 64 < 32 { 0.125 } else { -0.125 });
            }
            writer.write_audio(&pcm).unwrap();
        }
    }
    writer.finish().unwrap();
    let info = ct_media::probe(path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert_eq!(info.audio.len(), usize::from(audio.is_some()));
    info
}
