use super::*;

#[test]
fn raw_aac_padding_and_an_exact_edit_have_distinct_sample_counts() {
    let edit = mp4::Edit {
        first: Clock::new(1, 8).unwrap(),
        end: Clock::new(17, 8).unwrap(),
        media_time: 1024,
    };
    let priming = edit.first.sub(Clock::new(1024, 48_000).unwrap()).unwrap();
    assert_eq!(
        audio_interval(priming, 48_000, 1024, 1024, (1024, 0), edit).unwrap(),
        (1024, 1024)
    );
    let last = edit.first.add(Clock::new(95_232, 48_000).unwrap()).unwrap();
    assert_eq!(
        audio_interval(last, 48_000, 1024, 768, (0, 0), edit).unwrap(),
        (0, 768)
    );
    // A sample-table duration may not silently repair an invalid skip extent.
    assert!(audio_interval(last, 48_000, 1024, 768, (1025, 0), edit).is_err());
    let off_grid = mp4::Edit {
        end: last.add(Clock::new(1, 44_100).unwrap()).unwrap(),
        ..edit
    };
    assert!(audio_interval(last, 48_000, 1024, 1024, (0, 0), off_grid).is_err());
}

#[test]
fn pre_cancel_does_not_open_an_output() {
    let cancelled = AtomicBool::new(true);
    assert!(matches!(
        audit_recording(Path::new("not-an-input.mp4"), &cancelled),
        Err(MediaError::Cancelled)
    ));
    assert!(skip_samples(&[0; 9]).is_err());
    assert_eq!(
        skip_samples(&[0, 4, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap(),
        (1024, 0)
    );
}

/// Generated codec acceptance, not a device recording or a generic MP4 claim.
#[test]
fn own_h264_aac_output_counts_decoded_priming_and_presented_tail() {
    use crate::{AudioSettings, Chapter, MediaWriter, RateControl, VideoSettings};
    let dir = Fixture::new();
    let path = dir.0.join("recording.mp4");
    let video = VideoSettings {
        encoder: "libx264".into(),
        width: 64,
        height: 48,
        frame_rate: FrameRate { num: 10, den: 1 },
        rate: RateControl::Quality(20),
        keyframe_interval: Some(10),
        preset: Some("ultrafast".into()),
    };
    let audio = AudioSettings {
        encoder: "aac".into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: Some(128_000),
    };
    let chapters = [Chapter {
        start: Time::from_millis(500),
        end: Time::from_millis(2000),
        title: "A later chapter".into(),
    }];
    let mut writer = MediaWriter::create(&path, Some(&video), Some(&audio), &chapters).unwrap();
    let pixels = [20, 80, 180, 255].repeat(64 * 48);
    for frame in 0..20 {
        writer.write_video(&pixels, 64, 48).unwrap();
        let samples = (0..4800)
            .flat_map(|n| {
                let phase = ((frame * 4800 + n) % 200) as f32 / 200.0;
                [phase * 0.1, -phase * 0.1]
            })
            .collect::<Vec<_>>();
        writer.write_audio(&samples).unwrap();
    }
    writer.finish().unwrap();
    let before = std::fs::read(&path).unwrap();
    let observed = audit_recording(&path, &AtomicBool::new(false)).unwrap();
    assert_eq!(observed.origin, Time::ZERO);
    assert_eq!(observed.video.stream_index, 0);
    assert_eq!(observed.video.size, [64, 48]);
    assert_eq!(observed.video.frame_rate, FrameRate { num: 10, den: 1 });
    assert_eq!(observed.video.frames, 20);
    assert_eq!(observed.video.first, Time::ZERO);
    assert_eq!(observed.video.end, Time::from_millis(2000));
    assert_eq!(observed.audio.stream_index, 1);
    assert_eq!(observed.audio.sample_rate, 48_000);
    assert_eq!(observed.audio.channels, 2);
    assert_eq!(observed.audio.decoded_samples, 97_280);
    assert_eq!(observed.audio.leading_skipped_samples, 1024);
    assert_eq!(observed.audio.trailing_padding_samples, 256);
    assert_eq!(observed.audio.presented_samples, 96_000);
    assert_eq!(observed.audio.first, Time::ZERO);
    assert_eq!(observed.audio.end, Time::from_millis(2000));
    assert_eq!(observed.end, Time::from_millis(2000));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

struct Fixture(std::path::PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ct-recording-presentation-{}-{nonce}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("RETAINED_GENERATED_TEST_ARTIFACTS={}", self.0.display());
        } else {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// The writer-side counterpart to the B1 capture range [3.24 s, 11 s). The
/// engine's source-range selection is tested by its caller; this test feeds the
/// literal output frame/sample counts and audits the actual resulting file.
#[test]
fn flick_movie_partial_range_has_distinct_actual_video_and_audio_ends() {
    use crate::{
        AudioSettings, Chapter, Container, MediaWriter, MuxOptions, RateControl, VideoSettings,
        WriterOptions,
    };
    let dir = Fixture::new();
    let path = dir.0.join("partial-range-flicks.mp4");
    let video = VideoSettings {
        encoder: "libx264".into(),
        width: 64,
        height: 48,
        frame_rate: FrameRate { num: 30, den: 1 },
        rate: RateControl::Quality(20),
        keyframe_interval: Some(30),
        // Includes ordinary H264 frame reordering, unlike the ultrafast control.
        preset: Some("fast".into()),
    };
    let audio = AudioSettings {
        encoder: "aac".into(),
        sample_rate: 48_000,
        channels: 1,
        bitrate: Some(96_000),
    };
    let options = WriterOptions {
        mux: Some(MuxOptions {
            container: Container::Mp4,
            fast_start: true,
        }),
        movie_timescale: Some(705_600_000),
        ..Default::default()
    };
    let chapters = [Chapter {
        start: Time(183_456_000), // A root chapter at 3.5 s rebased by 3.24 s.
        end: Time(5_475_456_000),
        title: "Captured later chapter".into(),
    }];
    // The private profile keeps these exact points in its manifest. The native
    // chapter mux's custom-clock combination is refused before file creation;
    // ordinary default-clock chapter acceptance is covered separately above.
    let refused = dir.0.join("unsupported-flicks-chapters.mp4");
    assert!(
        MediaWriter::create_with_options(
            &refused,
            Some(&video),
            Some(&audio),
            &chapters,
            None,
            &options
        )
        .is_err()
    );
    assert!(!refused.exists());
    let mut writer =
        MediaWriter::create_with_options(&path, Some(&video), Some(&audio), &[], None, &options)
            .unwrap();
    let mut remaining = 372_480usize;
    for frame in 0..233 {
        let pixels = [20, (frame % 200) as u8, 180, 255].repeat(64 * 48);
        writer.write_video(&pixels, 64, 48).unwrap();
        let count = remaining.min(1600);
        let samples = (0..count)
            .map(|n| (((frame * 1600 + n) % 200) as f32 / 200.0 - 0.5) * 0.1)
            .collect::<Vec<_>>();
        writer.write_audio(&samples).unwrap();
        remaining -= count;
    }
    assert_eq!(remaining, 0);
    writer.finish().unwrap();
    let original = std::fs::read(&path).unwrap();

    // Directly verify both version-1 edit values at their exact movie timescale,
    // independently of the decoder's stream duration metadata.
    let movie = mp4::read(&mut File::open(&path).unwrap(), &AtomicBool::new(false)).unwrap();
    let video_edit = movie
        .tracks
        .iter()
        .find(|t| t.kind == *b"vide")
        .unwrap()
        .edit
        .unwrap();
    let audio_edit = movie
        .tracks
        .iter()
        .find(|t| t.kind == *b"soun")
        .unwrap()
        .edit
        .unwrap();
    assert_eq!(video_edit.first.ticks().unwrap(), Time::ZERO);
    assert_eq!(video_edit.end.ticks().unwrap(), Time(5_480_160_000));
    assert_eq!(audio_edit.first.ticks().unwrap(), Time::ZERO);
    assert_eq!(audio_edit.end.ticks().unwrap(), Time(5_475_456_000));

    let actual = audit_recording(&path, &AtomicBool::new(false)).unwrap();
    assert_eq!(actual.origin, Time::ZERO);
    assert_eq!(actual.video.stream_index, 0);
    assert_eq!(actual.video.frame_rate, FrameRate { num: 30, den: 1 });
    assert_eq!(actual.video.frames, 233);
    assert_eq!(actual.video.first, Time::ZERO);
    assert_eq!(actual.video.end, Time(5_480_160_000));
    assert_eq!(actual.audio.stream_index, 1);
    assert_eq!(
        (actual.audio.sample_rate, actual.audio.channels),
        (48_000, 1)
    );
    assert_eq!(actual.audio.decoded_samples, 373_760);
    assert_eq!(actual.audio.leading_skipped_samples, 1024);
    assert_eq!(actual.audio.trailing_padding_samples, 256);
    assert_eq!(actual.audio.presented_samples, 372_480);
    assert_eq!(actual.audio.first, Time::ZERO);
    assert_eq!(actual.audio.end, Time(5_475_456_000));
    assert_eq!(actual.end, Time(5_480_160_000));
    assert_eq!(actual.video.end.0 - actual.audio.end.0, 4_704_000);
    assert_eq!(std::fs::read(&path).unwrap(), original);
}
