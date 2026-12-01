use super::*;

#[test]
fn display_rotation_keeps_every_corner_and_alpha() {
    let frame = VideoFrame {
        pts: Time(123),
        width: 2,
        height: 3,
        rgba: (1..=6).flat_map(|n| [n, 0, 0, n * 20]).collect(),
    };
    for (angle, expected) in [
        (0, vec![1, 2, 3, 4, 5, 6]),
        (90, vec![5, 3, 1, 6, 4, 2]),
        (180, vec![6, 5, 4, 3, 2, 1]),
        (270, vec![2, 4, 6, 1, 3, 5]),
    ] {
        let rotated = rotate(frame.clone(), angle);
        assert_eq!(rotated.pts, frame.pts);
        assert_eq!(
            rotated
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[0])
                .collect::<Vec<_>>(),
            expected
        );
        assert!(
            rotated
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == p[0] * 20)
        );
        assert_eq!(
            [rotated.width, rotated.height],
            if angle % 180 == 0 { [2, 3] } else { [3, 2] }
        );
    }
}

#[test]
fn selected_stream_seek_and_output_bounds_use_real_decoded_frames() {
    use crate::{MediaWriter, RateControl, VideoSettings, VideoStream};
    use ct_model::FrameRate;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/filmstrip-media-{stamp}"));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("two-streams.mkv");
    let stream = VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width: 32,
            height: 16,
            frame_rate: FrameRate::new(2, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(2),
            preset: None,
        },
        title: None,
        input: Default::default(),
    };
    let mut writer = MediaWriter::create_multi(&path, &[stream.clone(), stream], &[], &[]).unwrap();
    for color in [[20, 240, 30, 255], [30, 40, 240, 255], [230, 210, 20, 255]] {
        writer
            .write_video_to(0, &[240, 20, 20, 255].repeat(32 * 16), 32, 16)
            .unwrap();
        writer
            .write_video_to(1, &color.repeat(32 * 16), 32, 16)
            .unwrap();
    }
    writer.finish().unwrap();
    {
        let mut selected = ThumbnailDecoder::open(&path, 1, 90, [12, 8]).unwrap();
        for (at, color) in [
            (0.6, [30, 40, 240]),
            (0.1, [20, 240, 30]),
            (1.2, [230, 210, 20]),
        ] {
            let frame = selected.frame_at(Time::from_seconds(at)).unwrap();
            assert!(frame.width <= 12 && frame.height <= 8);
            assert!(
                frame.width < frame.height,
                "display rotation remains portrait"
            );
            let pixel = frame.pixel(frame.width / 2, frame.height / 2);
            assert!(
                pixel[..3]
                    .iter()
                    .zip(color)
                    .all(|(a, b)| a.abs_diff(b) <= 3),
                "{pixel:?}"
            );
        }
        let mut other = ThumbnailDecoder::open(&path, 0, 0, [12, 8]).unwrap();
        assert!(other.frame_at(Time::from_seconds(0.6)).unwrap().pixel(2, 2)[0] > 230);
        assert!(ThumbnailDecoder::open(&path, 2, 0, [12, 8]).is_err());
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(folder).unwrap();
}
