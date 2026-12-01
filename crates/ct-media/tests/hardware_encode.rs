//! Explicit hardware encoding acceptance using generated pictures only.
//! Decoding is the ordinary software reference path, not hardware decoding.

#[path = "hardware_encode/oracle.rs"]
mod oracle;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ct_media::{Container, MediaWriter, MuxOptions, RateControl, VideoDecoder, VideoSettings};
use ct_model::{FrameRate, Time};

#[test]
#[ignore = "Requires NVIDIA NVENC; synthetic pixels only, no screen or device capture"]
fn h264_nvenc_generated_roundtrip() {
    roundtrip("h264_nvenc");
}

#[test]
#[ignore = "Requires AMD AMF; synthetic pixels only, no screen or device capture"]
fn h264_amf_generated_roundtrip() {
    roundtrip("h264_amf");
}

fn roundtrip(name: &str) {
    ct_media::init();
    let codec = ct_media::ffmpeg::encoder::find_by_name(name).unwrap_or_else(|| {
        panic!("UNAVAILABLE: requested encoder {name} is absent from this FFmpeg build")
    });
    assert_eq!(codec.name(), name);
    let owned = OwnedOutput::new(name);
    let path = owned.path();
    let settings = VideoSettings {
        encoder: name.into(),
        width: oracle::WIDTH,
        height: oracle::HEIGHT,
        frame_rate: FrameRate::new(30_000, 1_001),
        rate: RateControl::Quality(18),
        keyframe_interval: Some(30),
        preset: None,
    };
    let options = ct_media::WriterOptions {
        mux: Some(MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        }),
        ..Default::default()
    };
    // MediaWriter opens this exact named encoder. It has no software-fallback
    // branch, unlike the application export selection/fallback layer.
    let mut writer =
        MediaWriter::create_with_options(&path, Some(&settings), None, &[], None, &options)
            .unwrap_or_else(|error| {
                panic!(
                    "OPEN_FAILED/UNAVAILABLE: requested {name} could not open: {error}; {}. \
             No fallback or skipped acceptance. Driver absence and initialization \
             failure cannot be distinguished by this native error alone.",
                    ct_media::ffmpeg_version()
                )
            });
    println!(
        "OPENED exact encoder {name}; {}",
        ct_media::ffmpeg_version()
    );
    for index in 0..oracle::FRAMES {
        let frame = oracle::picture(index);
        writer
            .write_video(&frame.rgba, frame.width, frame.height)
            .unwrap_or_else(|error| panic!("FAIL: {name} write frame {index}: {error}"));
    }
    writer
        .finish()
        .unwrap_or_else(|error| panic!("FAIL: {name} drain/finish: {error}"));
    assert!(std::fs::metadata(&path).unwrap().len() <= 16 * 1024 * 1024);

    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    let video = &info.video[0];
    assert_eq!(video.codec, "h264");
    assert_eq!([video.width, video.height], [oracle::WIDTH, oracle::HEIGHT]);
    assert_eq!(video.frame_rate, Some(settings.frame_rate));
    assert!((info.duration - oracle::time(oracle::FRAMES)).abs() <= Time::from_millis(2));
    check_raw_packets(&path, video.index);

    let mut decoder = VideoDecoder::open(&path, Some(video.index)).unwrap();
    let mut sequence = oracle::Sequence::default();
    while let Some(frame) = decoder.next_frame().unwrap() {
        sequence
            .push(&frame)
            .unwrap_or_else(|error| panic!("FAIL: {name} decoded frame: {error}"));
    }
    sequence.finish().unwrap();
    // Also seek across the requested GOP boundary. This cannot be satisfied by
    // a decoder returning its previous picture or by treating packet DTS as PTS.
    let frame = decoder.frame_at(oracle::time(37)).unwrap().unwrap();
    oracle::check_picture(&frame, 37).unwrap();
    drop(decoder);
    owned.clean();
    println!(
        "PASS: {name}, 60 hardware-encoded frames, software-decoded content/PTS and seek; files removed"
    );
}

fn check_raw_packets(path: &Path, video_index: usize) {
    let mut input = ct_media::ffmpeg::format::input(path).unwrap();
    let mut timestamps = Vec::with_capacity(oracle::FRAMES as usize);
    let mut later_keyframe = false;
    loop {
        let mut packet = ct_media::ffmpeg::Packet::empty();
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ct_media::ffmpeg::Error::Eof) => break,
            Err(error) => panic!("FAIL: read encoded hardware packet: {error}"),
        }
        assert_eq!(packet.stream(), video_index);
        assert!(
            timestamps.len() < oracle::FRAMES as usize,
            "unexpected extra encoded packets"
        );
        let base = input.stream(video_index).unwrap().time_base();
        let pts = Time::from_rational(
            packet
                .pts()
                .expect("hardware packet has a presentation timestamp"),
            base.numerator().into(),
            base.denominator().into(),
        );
        later_keyframe |= packet.is_key() && oracle::is_later_seek_keyframe(pts);
        timestamps.push(pts);
    }
    // VideoDecoder normalizes the stream's start. Raw packet timestamps ensure
    // that normalization does not conceal an offset of the entire recording.
    oracle::check_raw_timestamps(&timestamps).unwrap();
    assert!(
        later_keyframe,
        "cross-GOP seek requires an actual later keyframe before frame 37"
    );
}

struct OwnedOutput(PathBuf);

impl OwnedOutput {
    fn new(name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"));
        std::fs::create_dir_all(root).unwrap();
        let directory = root.join(format!(
            "hardware-{name}-{}-{stamp}-{}-世界",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    fn path(&self) -> PathBuf {
        self.0.join("generated frames.mkv")
    }

    fn clean(self) {
        std::fs::remove_file(self.path()).expect("remove owned generated hardware output");
        std::fs::remove_dir(&self.0).expect("remove the now-empty private directory");
        assert!(!self.0.exists());
    }
}

impl Drop for OwnedOutput {
    fn drop(&mut self) {
        // Panic cleanup is best effort; normal completion asserts both removals.
        let _ = std::fs::remove_file(self.path());
        let _ = std::fs::remove_dir(&self.0);
    }
}
