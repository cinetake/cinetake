//! Shared generated/test-remux support; caller owns input/output paths.
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

use crate::ffmpeg_tools;

pub fn write_wav(path: &Path, samples: &[i16]) {
    let size = u32::try_from(samples.len() * 2).unwrap();
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(size + 36).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&16_000_u32.to_le_bytes());
    bytes.extend_from_slice(&32_000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&size.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    fs::File::create_new(path)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
}

fn run(directory: &Path, label: &str, command: &mut Command) -> Vec<u8> {
    fs::write(
        directory.join(format!("{label}.command.txt")),
        format!("{command:?}\n"),
    )
    .unwrap();
    let output = command.output().unwrap();
    fs::write(
        directory.join(format!("{label}.stdout.log")),
        &output.stdout,
    )
    .unwrap();
    fs::write(
        directory.join(format!("{label}.stderr.log")),
        &output.stderr,
    )
    .unwrap();
    assert!(
        output.status.success(),
        "fixture {label}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// Caller owns `directory` and both input files. The explicit video filter avoids
/// encoder-grid quantization of a 250ms input offset at 25fps. Actual starts and
/// first packet PTS still must pass before the fixture is usable by product tests.
pub fn mux(directory: &Path, a: &Path, b: &Path, video_seconds: &str) -> PathBuf {
    let source = directory.join("joint.mkv");
    assert!(!source.exists());
    run(
        directory,
        "joint-mux",
        Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-n",
                "-copyts",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg(format!(
                "color=black:size=16x16:rate=25:duration={video_seconds}"
            ))
            .args(["-itsoffset", "0.125", "-i"])
            .arg(a)
            .args(["-itsoffset", "0.625", "-i"])
            .arg(b)
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-map",
                "2:a:0",
                "-vf",
                "settb=expr=1/1000,setpts=PTS+250",
                "-c:v",
                "ffv1",
                "-enc_time_base:v",
                "1/1000",
                "-fps_mode:v",
                "passthrough",
                "-c:a",
                "copy",
                "-avoid_negative_ts",
                "disabled",
            ])
            .arg(&source),
    );
    let bytes = run(
        directory,
        "joint-probe",
        Command::new(ffmpeg_tools::tool("ffprobe"))
            .args([
                "-v",
                "error",
                "-show_streams",
                "-show_packets",
                "-of",
                "json",
            ])
            .arg(&source),
    );
    let probe: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let streams = probe["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 3, "joint fixture stream count");
    let packets = probe["packets"].as_array().unwrap();
    for (index, kind, start) in [(0, "video", 250), (1, "audio", 125), (2, "audio", 625)] {
        assert_eq!(streams[index]["index"], index);
        assert_eq!(streams[index]["codec_type"], kind);
        assert_eq!(streams[index]["time_base"], "1/1000");
        assert_eq!(streams[index]["start_pts"], start, "stream {index} start");
        let first = packets
            .iter()
            .find(|packet| packet["stream_index"] == index)
            .unwrap();
        assert_eq!(first["pts"], start, "stream {index} first packet");
    }
    source
}
