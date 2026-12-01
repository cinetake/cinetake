use super::{Case, expected, same};
use ct_engine::export::{ExportError, ExportKind, export};
use ct_media::{AudioSettings, VideoDecoder};
use ct_model::{FrameRate, Time};
use std::sync::atomic::{AtomicBool, Ordering};

use super::output;

#[test]
fn nonzero_range_and_output_fps_preserve_scoped_pixels_with_audio_and_gif() {
    let case = Case::new(false);
    let directory = output::Directory::new();
    let gpu = ct_render::headless_device().unwrap();
    for (name, kind, fps, audio_count) in [
        ("scoped-silent.mkv", output::video(None), 10, 0),
        (
            "scoped-audio.mkv",
            output::video(Some(AudioSettings {
                encoder: "pcm_s16le".into(),
                sample_rate: 44_100,
                channels: 1,
                bitrate: None,
            })),
            25,
            1,
        ),
        ("scoped.gif", ExportKind::Gif, 10, 0),
    ] {
        let mut job = output::job(directory.0.join(name), kind);
        job.size = Case::SIZE;
        job.frame_rate = FrameRate::new(fps, 1);
        job.range = (
            Time::from_millis(1_300),
            Time::from_millis(1_300) + job.frame_rate.time_of_frame(3),
        );
        let reference: Vec<_> = (0..3)
            .map(|index| {
                expected(
                    &case,
                    job.range.0 + job.frame_rate.time_of_frame(index),
                    &gpu,
                )
            })
            .collect();
        export(
            &case.project,
            &job,
            Some(&gpu),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let metadata = ct_media::probe(&job.path).unwrap();
        assert_eq!(metadata.audio.len(), audio_count, "{name}");
        if audio_count != 0 {
            assert_eq!(metadata.audio[0].sample_rate, 44_100);
            assert_eq!(metadata.audio[0].channels, 1);
        }
        // A GIF's global palette/error diffusion is not pointwise rounding. Feed
        // independently computed frames through the same codec, then compare its
        // decoded output. This tests dispatch/clock behavior, not GIF internals.
        let mut reference_gif = if matches!(job.kind, ExportKind::Gif) {
            let path = directory.0.join("scoped-reference.gif");
            let mut writer =
                ct_media::GifWriter::create(&path, job.size[0], job.size[1], job.frame_rate)
                    .unwrap();
            for rgba in &reference {
                writer.write_frame(rgba).unwrap();
            }
            writer.finish().unwrap();
            Some(VideoDecoder::open(&path, None).unwrap())
        } else {
            None
        };
        let mut decoder = VideoDecoder::open(&job.path, None).unwrap();
        for (index, rgba) in reference.iter().enumerate() {
            let frame = decoder
                .next_frame()
                .unwrap()
                .expect("exported scoped frame");
            assert_eq!([frame.width, frame.height], Case::SIZE);
            if let Some(reference) = &mut reference_gif {
                let encoded = reference
                    .next_frame()
                    .unwrap()
                    .expect("reference GIF frame");
                same(&frame.rgba, &encoded.rgba, &format!("{name} frame{index}"));
            } else {
                same(&frame.rgba, rgba, &format!("{name} frame{index}"));
            }
        }
        assert!(decoder.next_frame().unwrap().is_none());
        if let Some(reference) = &mut reference_gif {
            assert!(reference.next_frame().unwrap().is_none());
        }
    }
    let directory_path = directory.0.clone();
    drop(directory);
    assert!(!directory_path.exists());
    case.finish();
}

#[test]
fn cancellation_after_scoped_prefix_keeps_existing_output_and_removes_staging() {
    let case = Case::new(false);
    let directory = output::Directory::new();
    let path = directory.0.join("existing.mkv");
    std::fs::write(&path, b"existing output bytes").unwrap();
    let mut job = output::job(path.clone(), output::video(None));
    job.size = Case::SIZE;
    let cancel = AtomicBool::new(false);
    let mut computed = 0;
    let result = export(&case.project, &job, None, &cancel, |progress| {
        computed = computed.max(progress.done);
        if progress.done == 1 {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(matches!(result, Err(ExportError::Cancelled)), "{result:?}");
    assert_eq!(
        computed, 1,
        "cancellation must follow actual scoped computation"
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"existing output bytes");
    assert_eq!(std::fs::read_dir(&directory.0).unwrap().count(), 1);
    let directory_path = directory.0.clone();
    drop(directory);
    assert!(!directory_path.exists());
    case.finish();
}
