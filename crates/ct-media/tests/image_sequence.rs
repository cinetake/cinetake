use ct_media::image_sequence::{SequenceError, conform, discover};
use ct_media::{MediaWriter, RateControl, VideoDecoder, VideoSettings};
use ct_model::{FrameRate, Time};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn cancelled_discovery_stops_before_opening_the_directory() {
    let dir = folder("discovery-cancel");
    let first = dir.join("frame1.png");
    let cancel = AtomicBool::new(true);
    assert!(matches!(
        ct_media::image_sequence::discover_with_cancel(&first, &cancel),
        Err(SequenceError::Cancelled)
    ));
    std::fs::write(&first, []).unwrap();
    cancel.store(false, Ordering::Relaxed);
    assert_eq!(
        ct_media::image_sequence::discover_with_cancel(&first, &cancel).unwrap(),
        discover(&first).unwrap()
    );
}

fn folder(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sequence-{name}-{stamp}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn image(path: &Path, size: [u32; 2], rgba: [u8; 4]) {
    let settings = VideoSettings {
        encoder: "png".into(),
        width: size[0],
        height: size[1],
        frame_rate: FrameRate::FPS_30,
        rate: RateControl::Quality(0),
        keyframe_interval: None,
        preset: None,
    };
    let mut writer = MediaWriter::create_with_options(
        path,
        Some(&settings),
        None,
        &[],
        None,
        &ct_media::WriterOptions {
            preserve_alpha: true,
            ..Default::default()
        },
    )
    .unwrap();
    writer
        .write_video(&rgba.repeat((size[0] * size[1]) as usize), size[0], size[1])
        .unwrap();
    writer.finish().unwrap();
}

#[test]
fn discovery_uses_numbers_and_rejects_gaps_duplicate_padding_and_unnumbered_names() {
    let dir = folder("Кадры Unicode");
    for n in [10, 2, 9, 1, 8, 3, 7, 6, 5, 4] {
        std::fs::write(dir.join(format!("кадр{n}.png")), []).unwrap();
    }
    let plan = discover(&dir.join("кадр1.png")).unwrap();
    assert_eq!(plan.frames.len(), 10);
    assert_eq!(plan.frames[1].file_name().unwrap(), "кадр2.png");
    assert_eq!(plan.frames[9].file_name().unwrap(), "кадр10.png");
    assert_eq!(discover(&dir.join("кадр8.png")).unwrap().frames.len(), 3);
    std::fs::write(dir.join("кадр01.png"), []).unwrap();
    assert!(matches!(
        discover(&dir.join("кадр1.png")),
        Err(SequenceError::Duplicate(1))
    ));
    std::fs::remove_file(dir.join("кадр01.png")).unwrap();
    std::fs::remove_file(dir.join("кадр3.png")).unwrap();
    assert!(matches!(
        discover(&dir.join("кадр1.png")),
        Err(SequenceError::Gap(3))
    ));
    std::fs::write(dir.join("still.png"), []).unwrap();
    assert!(matches!(
        discover(&dir.join("still.png")),
        Err(SequenceError::Unnumbered)
    ));
}

#[test]
fn conform_preserves_alpha_pixels_frame_order_and_rational_rate() {
    let dir = folder("alpha Прозрачность");
    let colors = [[239, 31, 47, 128], [20, 230, 60, 64], [40, 50, 240, 255]];
    for (i, color) in colors.iter().enumerate() {
        image(&dir.join(format!("frame{:04}.png", i + 1)), [7, 3], *color);
    }
    let plan = discover(&dir.join("frame0001.png")).unwrap();
    let path = dir.join("result.mkv");
    let fps = FrameRate::new(30000, 1001);
    let mut events = Vec::new();
    let info = conform(&plan, fps, &path, &AtomicBool::new(false), |done, total| {
        events.push((done, total))
    })
    .unwrap();
    assert_eq!(info.duration, fps.time_of_frame(3));
    assert_eq!(info.video[0].frame_rate, Some(fps));
    assert_eq!(info.display_size(), Some([7, 3]));
    assert_eq!(events, vec![(1, 3), (2, 3), (3, 3)]);
    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    for color in colors {
        assert_eq!(decoder.next_frame().unwrap().unwrap().pixel(2, 2), color);
    }
    assert!(decoder.next_frame().unwrap().is_none());
    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    assert_eq!(
        decoder
            .frame_at(fps.time_of_frame(2))
            .unwrap()
            .unwrap()
            .pixel(2, 2),
        colors[2]
    );
    assert_eq!(
        decoder.frame_at(Time::ZERO).unwrap().unwrap().pixel(2, 2),
        colors[0]
    );
}

#[test]
fn mixed_dimensions_invalid_fps_and_cancellation_are_errors() {
    let dir = folder("errors");
    image(&dir.join("frame1.png"), [8, 4], [255; 4]);
    image(&dir.join("frame2.png"), [16, 4], [255; 4]);
    let plan = discover(&dir.join("frame1.png")).unwrap();
    let original = std::fs::read(&plan.frames[0]).unwrap();
    assert!(
        conform(
            &plan,
            FrameRate::FPS_30,
            &plan.frames[0],
            &AtomicBool::new(false),
            |_, _| {}
        )
        .is_err()
    );
    assert_eq!(std::fs::read(&plan.frames[0]).unwrap(), original);
    let path = dir.join("partial.mkv");
    assert!(matches!(
        conform(
            &plan,
            FrameRate::FPS_30,
            &path,
            &AtomicBool::new(false),
            |_, _| {}
        ),
        Err(SequenceError::Dimensions(_))
    ));
    let invalid = dir.join("invalid.mkv");
    assert!(matches!(
        conform(
            &plan,
            FrameRate { num: 0, den: 1 },
            &invalid,
            &AtomicBool::new(false),
            |_, _| {}
        ),
        Err(SequenceError::FrameRate)
    ));
    assert!(!invalid.exists());
    let cancel = AtomicBool::new(false);
    let result = conform(
        &plan,
        FrameRate::FPS_30,
        &dir.join("cancel.mkv"),
        &cancel,
        |done, _| {
            if done == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(SequenceError::Cancelled)));
}
