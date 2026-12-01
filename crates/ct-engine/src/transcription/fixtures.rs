//! Owned generated native inputs. No artifact-path environment prerequisite.
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::ffmpeg_tools;

static SERIAL: AtomicU64 = AtomicU64::new(0);

pub(super) struct Fixture {
    directory: PathBuf,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "ct-p4-app-source-{}-{nonce}-{serial}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let fixture = Self { directory };
        fixture.wav("mono-a.wav", 4_099, &super::A);
        fixture.wav("mono-b.wav", 4_099, &super::B);
        fixture
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        fs::File::create_new(self.path(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }

    fn wav(&self, name: &str, frames: usize, pattern: &[i16]) {
        let size = u32::try_from(frames * 2).unwrap();
        let mut bytes = Vec::with_capacity(44 + frames * 2);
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
        for frame in 0..frames {
            bytes.extend_from_slice(&pattern[frame % pattern.len()].to_le_bytes());
        }
        self.write(name, &bytes);
    }

    fn run(&self, label: &str, command: &mut Command) -> Vec<u8> {
        command.current_dir(&self.directory);
        self.write(
            &format!("{label}.command.txt"),
            format!("{command:?}\n").as_bytes(),
        );
        let output = command.output().unwrap();
        self.write(&format!("{label}.stdout.log"), &output.stdout);
        self.write(&format!("{label}.stderr.log"), &output.stderr);
        assert!(
            output.status.success(),
            "fixture {label} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn ffmpeg(&self) -> Command {
        let mut command = Command::new(ffmpeg_tools::tool("ffmpeg"));
        command.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n"]);
        command
    }

    pub(super) fn selection_and_origin(&self) {
        self.run(
            "selection",
            self.ffmpeg()
                .args([
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=black:s=16x16:r=25:d=0.32",
                    "-i",
                ])
                .arg(self.path("mono-a.wav"))
                .arg("-i")
                .arg(self.path("mono-b.wav"))
                .args([
                    "-map", "0:v:0", "-map", "1:a:0", "-map", "2:a:0", "-c:v", "ffv1", "-g", "1",
                    "-pix_fmt", "yuv420p", "-c:a", "copy",
                ])
                .arg(self.path("selected-stream.mkv")),
        );
        self.run(
            "origin",
            self.ffmpeg()
                .args(["-copyts", "-itsoffset", "0.125", "-i"])
                .arg(self.path("mono-b.wav"))
                .args([
                    "-map",
                    "0:a:0",
                    "-c:a",
                    "copy",
                    "-avoid_negative_ts",
                    "disabled",
                ])
                .arg(self.path("origin-125ms.mka")),
        );
        let probe = self.run(
            "probe-origin",
            Command::new(ffmpeg_tools::tool("ffprobe"))
                .args([
                    "-v",
                    "error",
                    "-show_streams",
                    "-show_packets",
                    "-of",
                    "json",
                ])
                .arg(self.path("origin-125ms.mka")),
        );
        let probe: serde_json::Value = serde_json::from_slice(&probe).unwrap();
        let streams = probe["streams"].as_array().unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0]["start_pts"], 125);
        assert_eq!(streams[0]["time_base"], "1/1000");
        assert_eq!(probe["packets"][0]["pts"], 125);
    }

    pub(super) fn gap_and_cap(&self) {
        self.run(
            "gap",
            self.ffmpeg()
                .arg("-i")
                .arg(self.path("mono-b.wav"))
                .args([
                    "-map",
                    "0:a:0",
                    "-af",
                    "asetnsamples=n=257:p=0,asetpts='PTS+if(gte(N,2056),0.125/TB,0)'",
                    "-c:a",
                    "pcm_s16le",
                    "-avoid_negative_ts",
                    "disabled",
                ])
                .arg(self.path("late-gap.mka")),
        );
        self.wav("over-limit.wav", 9_600_001, &[0]);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let _ = writeln!(
                std::io::stderr(),
                "RETAINED_P4_SOURCE_INPUTS={}",
                self.directory.display()
            );
        } else if let Err(error) = fs::remove_dir_all(&self.directory) {
            let _ = writeln!(
                std::io::stderr(),
                "RETAINED_P4_SOURCE_CLEANUP_FAILURE={} {error}",
                self.directory.display()
            );
        }
    }
}
