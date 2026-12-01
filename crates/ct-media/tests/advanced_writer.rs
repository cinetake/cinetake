use ct_media::{
    AudioSettings, Chapter, Container, EncoderPass, MediaWriter, MuxOptions, RateControl,
    VideoSettings, WriterOptions,
};
use ct_model::{FrameRate, Time};

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
#[path = "../../../tools/test_support/mp4_chapter_clock.rs"]
mod mp4_chapter_clock;

fn workspace(name: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("advanced-{name}-{stamp}"));
    std::fs::create_dir_all(&path).unwrap();
    path
}
fn video(encoder: &str) -> VideoSettings {
    VideoSettings {
        encoder: encoder.into(),
        width: 64,
        height: 64,
        frame_rate: FrameRate::new(10, 1),
        rate: RateControl::Vbr {
            average: 150_000,
            max: 300_000,
            buffer: 600_000,
        },
        keyframe_interval: Some(10),
        preset: None,
    }
}
fn encode(
    path: &std::path::Path,
    settings: &VideoSettings,
    options: &WriterOptions,
    chapters: &[Chapter],
) {
    encode_media(path, settings, options, chapters, None);
}

fn encode_media(
    path: &std::path::Path,
    settings: &VideoSettings,
    options: &WriterOptions,
    chapters: &[Chapter],
    audio: Option<&AudioSettings>,
) {
    let mut writer =
        MediaWriter::create_with_options(path, Some(settings), audio, chapters, None, options)
            .unwrap();
    write_frames(&mut writer, audio.is_some());
    writer.finish().unwrap();
}

fn write_frames(writer: &mut MediaWriter, with_audio: bool) {
    let silence = with_audio.then(|| vec![0.0; 4_800 * 2]);
    for frame in 0..20u8 {
        let mut pixels = vec![0; 64 * 64 * 4];
        for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel.copy_from_slice(&[(index as u8).wrapping_add(frame * 5), frame * 10, 80, 255]);
        }
        writer.write_video(&pixels, 64, 64).unwrap();
        if let Some(samples) = &silence {
            writer.write_audio(samples).unwrap();
        }
    }
}

#[test]
fn explicit_mux_ignores_extension_and_fast_start_moves_moov_before_media() {
    let dir = workspace("mux");
    let path = dir.join("wrong.extension");
    let options = WriterOptions {
        mux: Some(MuxOptions {
            container: Container::Mp4,
            fast_start: true,
        }),
        ..Default::default()
    };
    encode(&path, &video("libx264"), &options, &[]);
    let info = ct_media::probe(&path).unwrap();
    assert!(info.container.contains("mp4"));
    let bytes = std::fs::read(&path).unwrap();
    let at = |name: &[u8]| bytes.windows(4).position(|window| window == name).unwrap();
    assert!(at(b"moov") < at(b"mdat"));
}

#[test]
fn delayed_mp4_chapters_keep_exact_clocks_in_both_layouts() {
    let directory = workspace("chapter-clock");
    let chapters = [
        (250, 500, "Erster α"),
        (500, 1000, "Второй"),
        (1000, 2000, "Last"),
    ]
    .map(|(start, end, title)| Chapter {
        start: Time::from_millis(start),
        end: Time::from_millis(end),
        title: title.into(),
    });
    // FFmpeg's original zero-based sample table merges the first two durations.
    // Check both layouts and the AAC path from portable HTML acceptance.
    let aac = AudioSettings {
        encoder: "aac".into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: Some(128_000),
    };
    for (fast_start, with_audio) in [(false, false), (true, false), (true, true)] {
        let path = directory.join(format!("chapters-{fast_start}-{with_audio}.mp4"));
        let options = WriterOptions {
            mux: Some(MuxOptions {
                container: Container::Mp4,
                fast_start,
            }),
            ..Default::default()
        };
        encode_media(
            &path,
            &video("libx264"),
            &options,
            &chapters,
            with_audio.then_some(&aac),
        );
        let output = std::process::Command::new(ffmpeg_tools::tool("ffprobe"))
            .args([
                "-v",
                "error",
                "-show_chapters",
                "-show_entries",
                "format=duration:format_tags=comment",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let probe = String::from_utf8(output.stdout).unwrap();
        for (field, expected) in [
            ("start_time=", ["0.250000", "0.500000", "1.000000"]),
            // The pinned reader uses the media duration as the final end.
            ("end_time=", ["0.500000", "1.000000", "1.750000"]),
            ("TAG:title=", ["Erster α", "Второй", "Last"]),
        ] {
            assert_eq!(
                probe
                    .lines()
                    .filter_map(|line| line.strip_prefix(field))
                    .collect::<Vec<_>>(),
                expected
            );
        }
        assert_eq!(
            probe
                .lines()
                .filter_map(|line| line.strip_prefix("duration="))
                .collect::<Vec<_>>(),
            ["2.000000"]
        );
        assert!(!probe.contains("TAG:comment="));
        let info = ct_media::probe(&path).unwrap();
        assert_eq!(info.duration, Time::from_seconds(2.0));
        assert_eq!(info.audio.len(), usize::from(with_audio));
        let bytes = std::fs::read(&path).unwrap();
        let clock = mp4_chapter_clock::read(&bytes);
        assert_eq!(clock.movie_ms, 2000);
        assert_eq!(clock.track_ms, 2000);
        assert_eq!(clock.media_ms, 1750);
        assert_eq!(clock.gap_ms, 250);
        assert_eq!(clock.selected_media_ms, 1750);
        assert_eq!(clock.samples_ms, [(0, 250), (250, 750), (750, 1750)]);
        assert_eq!(
            clock.presentation_ms,
            [(250, 500), (500, 1000), (1000, 2000)]
        );
        let at = |name: &[u8]| bytes.windows(4).position(|window| window == name).unwrap();
        assert_eq!(at(b"moov") < at(b"mdat"), fast_start);
        let mut decoder = ct_media::VideoDecoder::open(&path, None).unwrap();
        let mut frames = 0;
        while decoder.next_frame().unwrap().is_some() {
            frames += 1;
        }
        assert_eq!(frames, 20);
    }
}

#[test]
#[cfg(windows)]
fn x265_finishes_two_pass_after_a_temporary_windows_sharing_violation() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let stats = dir.path().join("pass.log");
    let mut options = WriterOptions {
        mux: Some(MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        }),
        pass: EncoderPass::First(stats.clone()),
        ..Default::default()
    };
    let settings = video("libx265");
    let mut writer = MediaWriter::create_with_options(
        &dir.path().join("first.tmp"),
        Some(&settings),
        None,
        &[],
        None,
        &options,
    )
    .unwrap();
    write_frames(&mut writer, false);
    // Keep ordinary reads/writes enabled, as a scanner would, but withhold
    // delete sharing across encoder close. Release it while finalization retries.
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(dir.path().join("pass.log.temp"))
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        drop(held);
    });
    let finished = writer.finish();
    release.join().unwrap();
    finished.unwrap();
    assert!(stats.metadata().unwrap().len() > 0);
    assert!(!dir.path().join("pass.log.temp").exists());
    options.pass = EncoderPass::Second(stats);
    let output = dir.path().join("second.mkv");
    encode(&output, &settings, &options, &[]);
    let mut decoder = ct_media::VideoDecoder::open(&output, None).unwrap();
    let mut frames = 0;
    while decoder.next_frame().unwrap().is_some() {
        frames += 1;
    }
    assert_eq!(frames, 20);
}

#[test]
fn software_two_pass_statistics_are_written_and_consumed() {
    for encoder in ["libx264", "libx265", "libvpx-vp9"] {
        let dir = workspace(encoder);
        let stats = dir.join("stats.log");
        let mut options = WriterOptions {
            mux: Some(MuxOptions {
                container: Container::Matroska,
                fast_start: false,
            }),
            pass: EncoderPass::First(stats.clone()),
            ..Default::default()
        };
        encode(&dir.join("analysis.tmp"), &video(encoder), &options, &[]);
        assert!(std::fs::metadata(&stats).unwrap().len() > 0, "{encoder}");
        options.pass = EncoderPass::Second(stats);
        let path = dir.join("result.mkv");
        encode(&path, &video(encoder), &options, &[]);
        assert!(!ct_media::probe(&path).unwrap().video.is_empty());
        let mut decoder = ct_media::VideoDecoder::open(&path, None).unwrap();
        let mut frames = Vec::new();
        while let Some(frame) = decoder.next_frame().unwrap() {
            frames.push(frame.pixel(32, 32));
        }
        assert_eq!(frames.len(), 20, "{encoder}");
        assert!(frames[0][1] < 20, "first frame: {encoder} {:?}", frames[0]);
        assert!(
            frames[19][1] > 160,
            "last frame: {encoder} {:?}",
            frames[19]
        );
    }
}

/// The tags of a file as FFprobe reads them, by their names in lower case: those of
/// the file, and those of its streams, where Ogg keeps them.
fn tags(path: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    let output = std::process::Command::new(ffmpeg_tools::tool("ffprobe"))
        .args(["-v", "error", "-show_entries", "format_tags:stream_tags"])
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("TAG:")?.split_once('='))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.to_owned()))
        .collect()
}

const COMMENT: &str = "Contains AI-generated content (ai-image, ai-voice). Marked as synthetic media (EU AI Act Article 50).";

fn marking() -> Vec<(String, String)> {
    [
        ("comment", COMMENT),
        ("synthetic_media", "true"),
        ("ai_disclosure", "ai-image, ai-voice"),
    ]
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .to_vec()
}

/// Every container the editor writes keeps of the metadata of a file what
/// `Container::metadata` says it keeps, read back by FFprobe: every key, the comment
/// alone, or (GIF, which has a writer of its own) nothing. Without metadata a file
/// has none of the three keys.
#[test]
fn metadata_is_kept_as_each_container_keeps_it() {
    use ct_media::MetadataSupport;
    let directory = workspace("metadata");
    let sound = |encoder: &str| AudioSettings {
        encoder: encoder.into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: None,
    };
    let cases: [(Container, &str, Option<&str>, Option<&str>); 10] = [
        (Container::Mp4, "mp4", Some("libx264"), Some("aac")),
        (Container::Mp4, "m4a", None, Some("aac")),
        (Container::Mov, "mov", Some("libx264"), Some("pcm_s16le")),
        (Container::Matroska, "mkv", Some("libx264"), Some("aac")),
        (Container::WebM, "webm", Some("libvpx-vp9"), Some("libopus")),
        (Container::Avi, "avi", Some("libx264"), Some("pcm_s16le")),
        (Container::Wav, "wav", None, Some("pcm_s16le")),
        (Container::Mp3, "mp3", None, Some("libmp3lame")),
        (Container::Flac, "flac", None, Some("flac")),
        (Container::Ogg, "ogg", None, Some("libopus")),
    ];
    for (container, extension, picture, audio) in cases {
        for marked in [true, false] {
            let path = directory.join(format!("{marked}.{extension}"));
            let options = WriterOptions {
                mux: Some(MuxOptions {
                    container,
                    fast_start: false,
                }),
                metadata: if marked { marking() } else { Vec::new() },
                ..Default::default()
            };
            let picture = picture.map(video);
            let audio = audio.map(sound);
            let mut writer = MediaWriter::create_with_options(
                &path,
                picture.as_ref(),
                audio.as_ref(),
                &[],
                None,
                &options,
            )
            .unwrap_or_else(|error| panic!("{extension}: {error}"));
            if picture.is_some() {
                write_frames(&mut writer, audio.is_some());
            } else {
                writer.write_audio(&vec![0.0; 48_000 * 2]).unwrap();
            }
            writer.finish().unwrap();
            let found = tags(&path);
            let has = |name: &str| found.get(name).map(String::as_str);
            let keys = ["comment", "synthetic_media", "ai_disclosure"];
            let kept = keys.iter().filter(|name| has(name).is_some()).count();
            println!("{extension} (marked: {marked}): {found:?}");
            match (marked, container.metadata()) {
                (false, _) => assert_eq!(kept, 0, "{extension}: {found:?}"),
                (true, MetadataSupport::Keys) => {
                    assert_eq!(has("comment"), Some(COMMENT), "{extension}");
                    assert_eq!(has("synthetic_media"), Some("true"), "{extension}");
                    assert_eq!(
                        has("ai_disclosure"),
                        Some("ai-image, ai-voice"),
                        "{extension}"
                    );
                }
                (true, MetadataSupport::CommentOnly) => {
                    assert_eq!(has("comment"), Some(COMMENT), "{extension}");
                    assert_eq!(kept, 1, "{extension}: {found:?}");
                }
                (true, MetadataSupport::Nothing) => unreachable!("GIF has a writer of its own"),
            }
            // The file is the media it was without the metadata.
            let info = ct_media::probe(&path).unwrap();
            assert_eq!(info.video.len(), usize::from(picture.is_some()));
            assert_eq!(info.audio.len(), usize::from(audio.is_some()));
        }
    }
    assert_eq!(Container::Gif.metadata(), MetadataSupport::Nothing);
}

/// The repair of the chapter clock takes its room back from the metadata of the
/// file. Beside other metadata the room is reserved under a key of its own: the
/// chapters keep their exact clocks, the metadata stays, and the reserve is gone.
#[test]
fn delayed_mp4_chapters_keep_exact_clocks_beside_metadata() {
    let directory = workspace("chapter-clock-metadata");
    let chapters = [(250, 500, "One"), (500, 1000, "Two"), (1000, 2000, "Three")].map(
        |(start, end, title)| Chapter {
            start: Time::from_millis(start),
            end: Time::from_millis(end),
            title: title.into(),
        },
    );
    for fast_start in [false, true] {
        let path = directory.join(format!("chapters-{fast_start}.mp4"));
        let options = WriterOptions {
            mux: Some(MuxOptions {
                container: Container::Mp4,
                fast_start,
            }),
            metadata: marking(),
            ..Default::default()
        };
        encode(&path, &video("libx264"), &options, &chapters);
        let found = tags(&path);
        assert_eq!(found.get("comment").map(String::as_str), Some(COMMENT));
        assert_eq!(
            found.get("synthetic_media").map(String::as_str),
            Some("true")
        );
        assert_eq!(
            found.get("ai_disclosure").map(String::as_str),
            Some("ai-image, ai-voice")
        );
        assert!(
            !found.keys().any(|name| name.contains("reserve")),
            "{found:?}"
        );
        let bytes = std::fs::read(&path).unwrap();
        let reserve = b"ct-private-mp4-chapter-clock-reserve";
        assert!(!bytes.windows(reserve.len()).any(|window| window == reserve));
        let clock = mp4_chapter_clock::read(&bytes);
        assert_eq!(
            (clock.movie_ms, clock.media_ms, clock.gap_ms),
            (2000, 1750, 250)
        );
        assert_eq!(clock.samples_ms, [(0, 250), (250, 750), (750, 1750)]);
        assert_eq!(
            clock.presentation_ms,
            [(250, 500), (500, 1000), (1000, 2000)]
        );
        let at = |name: &[u8]| bytes.windows(4).position(|window| window == name).unwrap();
        assert_eq!(at(b"moov") < at(b"mdat"), fast_start);
        let mut decoder = ct_media::VideoDecoder::open(&path, None).unwrap();
        let mut frames = 0;
        while decoder.next_frame().unwrap().is_some() {
            frames += 1;
        }
        assert_eq!(frames, 20);
    }
}

#[test]
fn ordinary_video_writes_bt709_levels_and_matching_tags() {
    use std::process::Command;
    let tmp = tempfile::tempdir().unwrap();
    for (width, height, codec, extension) in [
        (64, 48, "libx264", "mp4"),
        (1280, 720, "libx264", "mp4"),
        (64, 48, "prores_ks", "mov"),
    ] {
        let path = tmp.path().join(format!("{height}.{extension}"));
        let settings = VideoSettings {
            width,
            height,
            rate: RateControl::Quality(0),
            ..video(codec)
        };
        let mut writer = MediaWriter::create(&path, Some(&settings), None, &[]).unwrap();
        writer
            .write_video(
                &[255, 0, 0, 255].repeat((width * height) as usize),
                width,
                height,
            )
            .unwrap();
        writer.finish().unwrap();
        let tags = Command::new(ffmpeg_tools::tool("ffprobe"))
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=color_space,color_range,color_transfer,color_primaries:frame=color_space,color_range,color_transfer,color_primaries",
                "-of",
                "flat",
            ])
            .arg(&path)
            .output()
            .unwrap();
        assert!(tags.status.success());
        let tags = String::from_utf8(tags.stdout).unwrap();
        let has = |key: &str, value: &str| {
            let expected = format!(r#"{key}="{value}""#);
            tags.lines().any(|line| line == expected)
        };
        for scope in ["frames.frame.0", "streams.stream.0"] {
            for field in ["color_space", "color_transfer", "color_primaries"] {
                assert!(has(&format!("{scope}.{field}"), "bt709"), "{codec}: {tags}");
            }
        }
        assert!(has("frames.frame.0.color_range", "tv"), "{codec}: {tags}");
        // FFprobe 8.0 reports the ProRes MOV stream range as unknown even when
        // its decoded frame is limited-range. FFprobe 8.1 reports TV for both.
        assert!(
            has("streams.stream.0.color_range", "tv")
                || (codec == "prores_ks" && has("streams.stream.0.color_range", "unknown")),
            "{codec}: {tags}"
        );
        let yuv = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-v", "error", "-i"])
            .arg(&path)
            .args([
                "-frames:v",
                "1",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .unwrap();
        assert!(yuv.status.success());
        // Limited-range BT.709 red is Y=63; the BT.601 conversion yields 81.
        assert!(
            yuv.stdout[0].abs_diff(63) <= 2,
            "red luma {}",
            yuv.stdout[0]
        );
    }
}
