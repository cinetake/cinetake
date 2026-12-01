use super::*;
use crate::{
    AudioDecoder, AudioSettings, Container, MediaWriter, MuxOptions, RateControl, VideoDecoder,
    VideoSettings, WriterOptions,
};
use ct_model::{FrameRate, Time};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

/// Six frames of 64 by 48, written by `encoder` into the container the name asks
/// for.
fn picture(path: &Path, encoder: &str) {
    let settings = VideoSettings {
        encoder: encoder.into(),
        width: 64,
        height: 48,
        frame_rate: FrameRate::FPS_30,
        rate: RateControl::Quality(if encoder == "ffv1" { 0 } else { 23 }),
        keyframe_interval: Some(30),
        preset: None,
    };
    let mut writer = MediaWriter::create(path, Some(&settings), None, &[]).unwrap();
    for frame in 0..6u8 {
        let rgba: Vec<u8> = (0..64 * 48)
            .flat_map(|pixel| [(pixel % 251) as u8, frame * 40, 90, 255])
            .collect();
        writer.write_video(&rgba, 64, 48).unwrap();
    }
    writer.finish().unwrap();
}

/// A tenth of a second of sound in Matroska, written by `encoder`.
fn sound(path: &Path, encoder: &str) {
    let settings = AudioSettings {
        encoder: encoder.into(),
        sample_rate: 48_000,
        channels: 1,
        bitrate: None,
    };
    let options = WriterOptions {
        mux: Some(MuxOptions {
            container: Container::Matroska,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut writer =
        MediaWriter::create_with_options(path, None, Some(&settings), &[], None, &options).unwrap();
    let samples: Vec<f32> = (0..4800).map(|n| (n as f32 * 0.05).sin() * 0.25).collect();
    writer.write_audio(&samples).unwrap();
    writer.finish().unwrap();
}

/// Every reader of the crate that takes a path, on a picture file.
fn picture_opens(path: &Path) -> Vec<(&'static str, bool)> {
    vec![
        ("probe", crate::probe(path).is_ok()),
        ("layout", crate::stream_layout(path).is_ok()),
        ("extents", crate::stream_extents(path).is_ok()),
        ("decoder", VideoDecoder::open(path, None).is_ok()),
        (
            "thumbnail",
            crate::thumbnail(path, Time::ZERO, 64, 48).is_ok(),
        ),
        (
            "thumbnail strip",
            crate::ThumbnailDecoder::open(path, 0, 0, [64, 48]).is_ok(),
        ),
    ]
}

fn sound_opens(path: &Path) -> Vec<(&'static str, bool)> {
    vec![
        ("probe", crate::probe(path).is_ok()),
        ("layout", crate::stream_layout(path).is_ok()),
        ("decoder", AudioDecoder::open(path, None, 48_000, 1).is_ok()),
        (
            "waveform",
            crate::waveform(path, None, 16, &AtomicBool::new(false)).is_ok(),
        ),
    ]
}

fn all(opens: Vec<(&'static str, bool)>, expected: bool, what: &str) {
    for (reader, opened) in opens {
        assert_eq!(opened, expected, "{what}: {reader}");
    }
}

#[test]
fn names_mark_editing_copies_without_regard_to_case() {
    for name in [
        "m0000.v0.ctcopy",
        "m0003.a0.ctcopy",
        "M0000.V0.CTCOPY",
        "a b.ctcopy",
        "00000003.ctcopy",
    ] {
        assert!(named(&PathBuf::from("media").join(name)), "{name}");
    }
    for name in [
        "clip.mkv",
        "clip.mka",
        "ctcopy",
        "ctcopy.mkv",
        "clip.ctcopy.mkv",
        "clip.ctcopy.bak",
        "clip.ctcopyx",
    ] {
        assert!(!named(&PathBuf::from("media").join(name)), "{name}");
    }
    assert!(!named(Path::new("")));
}

/// A file under the name of an editing copy opens as FFV1 or 32-bit float PCM in
/// Matroska and as nothing else, for every reader; under another name the same
/// bytes open as they always did.
#[test]
fn a_file_named_as_an_editing_copy_opens_as_nothing_else() {
    let home = tempfile::tempdir().unwrap();
    let at = |name: &str| home.path().join(name);

    // What the editor writes as a copy opens under the name of one.
    // The writer of the test takes its container from the name; the copy then
    // gets the name of a copy.
    picture(&at("scene.mkv"), "ffv1");
    std::fs::copy(at("scene.mkv"), at("scene.ctcopy")).unwrap();
    all(picture_opens(&at("scene.ctcopy")), true, "FFV1 copy");
    sound(&at("voice.ctcopy"), "pcm_f32le");
    all(sound_opens(&at("voice.ctcopy")), true, "PCM copy");

    for (formats, codecs) in [(c"mov", c"ffv1"), (c"matroska", c"pcm_f32le")] {
        let result = crate::restricted_input::with_input_allowlist(formats, codecs, || {
            crate::probe(&at("scene.ctcopy"))
        });
        assert!(result.is_err());
    }

    // An MP4 with H.264, as a package brings it, put in the copy's place.
    picture(&at("clip.mp4"), "libx264");
    all(
        picture_opens(&at("clip.mp4")),
        true,
        "the MP4 under its own name",
    );
    std::fs::copy(at("clip.mp4"), at("replaced.ctcopy")).unwrap();
    all(picture_opens(&at("replaced.ctcopy")), false, "MP4 as copy");
    // The same in upper case, which names the same file where names fold.
    std::fs::copy(at("clip.mp4"), at("REPLACED.CTCOPY")).unwrap();
    all(
        picture_opens(&at("REPLACED.CTCOPY")),
        false,
        "MP4, upper case",
    );

    // The right container with another codec in it: the demuxer is allowed, the
    // stream is not.
    picture(&at("h264.mkv"), "libx264");
    all(picture_opens(&at("h264.mkv")), true, "H.264 in Matroska");
    std::fs::copy(at("h264.mkv"), at("h264.ctcopy")).unwrap();
    all(picture_opens(&at("h264.ctcopy")), false, "H.264 as copy");
    sound(&at("aac.mka"), "aac");
    all(sound_opens(&at("aac.mka")), true, "AAC in Matroska");
    std::fs::copy(at("aac.mka"), at("aac.ctcopy")).unwrap();
    all(sound_opens(&at("aac.ctcopy")), false, "AAC as copy");

    // No media at all, and a playlist that names another file.
    std::fs::write(at("text.ctcopy"), b"not a media file").unwrap();
    all(picture_opens(&at("text.ctcopy")), false, "text as copy");
    let list = format!("ffconcat version 1.0\nfile '{}'\n", "clip.mp4");
    std::fs::write(at("list.ctcopy"), list).unwrap();
    all(picture_opens(&at("list.ctcopy")), false, "playlist as copy");

    // The rule is the name's: nothing of it is left on the thread afterwards.
    all(picture_opens(&at("clip.mp4")), true, "the MP4 afterwards");
}
