use super::*;

#[test]
fn opened_encoder_receives_cbr_and_vbr_targets_and_buffer_sizes() {
    for (rate, average, minimum, maximum, buffer) in [
        (
            RateControl::Cbr {
                bitrate: 150_000,
                buffer: 300_000,
            },
            150_000,
            150_000,
            150_000,
            300_000,
        ),
        (
            RateControl::Vbr {
                average: 150_000,
                max: 300_000,
                buffer: 600_000,
            },
            150_000,
            0,
            300_000,
            600_000,
        ),
    ] {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ct-rate-target-{stamp}.mkv"));
        let settings = VideoSettings {
            encoder: "libx264".into(),
            width: 64,
            height: 64,
            frame_rate: FrameRate::new(10, 1),
            rate,
            keyframe_interval: None,
            preset: None,
        };
        let writer = MediaWriter::create(&path, Some(&settings), None, &[]).unwrap();
        // Check libavcodec's opened context, rather than trusting option dictionary names.
        // Padding and the bitrate measured over a short static clip are not equivalent
        // to a VBV target, so encoded byte count is deliberately not asserted here.
        // SAFETY: the writer owns this live context throughout these read-only accesses.
        let context = unsafe { &*writer.videos[0].encoder.as_ptr() };
        assert_eq!(context.bit_rate, average);
        assert_eq!(context.rc_min_rate, minimum);
        assert_eq!(context.rc_max_rate, maximum);
        assert_eq!(context.rc_buffer_size, buffer);
        drop(writer);
        std::fs::remove_file(path).unwrap();
    }
}
