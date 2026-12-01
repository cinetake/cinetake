//! Owned AAC payloads with independently counted, explicitly muxed timestamps.

use super::*;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

mod guards;

pub(super) struct Fixture {
    directory: PathBuf,
    files: Vec<PathBuf>,
    path: PathBuf,
    prefix: usize,
    pub(super) reference: Vec<f32>,
}

impl Fixture {
    pub(super) fn new(second_rate: u32) -> Self {
        Self::with_prefix(second_rate, 45)
    }

    pub(super) fn with_prefix(second_rate: u32, prefix: usize) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("ct-late-rate-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let mut fixture = Self {
            path: directory.join("timestamped.nut"),
            directory,
            files: Vec::new(),
            prefix,
            reference: Vec::new(),
        };
        let mut combined = Vec::new();
        let mut second = PathBuf::new();
        for (name, rate, frames) in [("first", RATE, prefix - 1), ("second", second_rate, 100)] {
            let path = fixture.file(&format!("{name}.aac"));
            run(Command::new(ffmpeg_tools::tool("ffmpeg"))
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-nostdin",
                    "-n",
                    "-f",
                    "lavfi",
                    "-i",
                ])
                .arg(format!(
                    "aevalsrc=0.2*sin(2*PI*997*t)|0.1*sin(2*PI*1597*t):s={rate}:d=4"
                ))
                .args([
                    "-map",
                    "0:a:0",
                    "-c:a",
                    "aac",
                    "-profile:a",
                    "aac_low",
                    // Disable noise substitution: decoder RNG history would make
                    // exact seek identity a codec-state test instead of a clock test.
                    "-aac_pns",
                    "0",
                    "-b:a",
                    "192000",
                    "-frames:a",
                ])
                .arg(frames.to_string())
                .args(["-f", "adts"])
                .arg(&path));
            let bytes = std::fs::read(&path).unwrap();
            guards::adts(&bytes, rate, frames + 1);
            combined.extend(bytes);
            second = path;
        }
        let raw = fixture.file("combined.aac");
        std::fs::write(&raw, &combined).unwrap();
        let step = 1024_i64 * 28_224_000 / i64::from(second_rate);
        let clock = format!("if(lt(N,{prefix}),N*602112,{prefix}*602112+(N-{prefix})*{step})");
        let filter = format!(
            "setts=pts='{clock}':dts='{clock}':duration='if(lt(N,{prefix}),602112,{step})':time_base=1/28224000"
        );
        fixture.files.push(fixture.path.clone());
        run(Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n", "-i"])
            .arg(raw)
            .args(["-map", "0:a:0", "-c:a", "copy", "-copytb", "1", "-bsf:a"])
            .arg(filter)
            .args(["-f", "nut"])
            .arg(&fixture.path));
        guards::muxed(&fixture.path, &combined, second_rate, prefix);
        fixture.reference = pcm(&fixture.path);
        let separate = pcm(&second);
        let first_samples = prefix * 1024 * 2;
        assert_eq!(fixture.reference.len(), first_samples + separate.len());
        // Independent CLI decoding validates the late reference after codec overlap
        // history. NUT's nominal packet.duration is deliberately not a clock oracle.
        let joined = &fixture.reference[first_samples + 8192 * 2..][..4096 * 2];
        let separate = &separate[8192 * 2..][..4096 * 2];
        assert_eq!(
            joined.iter().zip(separate).filter(|(a, b)| a != b).count(),
            0,
            "late CLI PCM validates the independent segment reference"
        );
        fixture
    }

    fn file(&mut self, name: &str) -> PathBuf {
        let path = self.directory.join(name);
        self.files.push(path.clone());
        path
    }

    pub(super) fn open(&self) -> AudioDecoder {
        self.open_with_policy(AudioDecodePolicy::Tolerant)
    }

    pub(super) fn open_with_policy(&self, policy: AudioDecodePolicy) -> AudioDecoder {
        let decoder = AudioDecoder::open_with_policy(&self.path, None, RATE, 2, policy).unwrap();
        assert_eq!(decoder.decoder.rate(), RATE);
        assert!(!decoder.clock.needs_counted_origin(RATE));
        decoder
    }

    pub(super) fn check_landing(&self, target: i64) {
        let mut decoder = self.open();
        decoder.seek(Time::from_samples(target, RATE)).unwrap();
        let mut packet = ffmpeg::Packet::empty();
        packet.read(&mut decoder.input).unwrap();
        let pts = packet.pts().unwrap();
        assert!(
            pts > self.prefix as i64 * 1024 && pts <= target,
            "packet seek must land inside later segment: {pts}"
        );
        assert!(
            target + 8192 - pts >= 4096,
            "reference window excludes codec seek priming"
        );
        if (packet.data().unwrap()[2] >> 2) & 15 == 4 {
            let input_offset = ((pts - self.prefix as i64 * 1024) * 44_100 + 24_000) / 48_000;
            assert_eq!(input_offset % 1024, 0);
            assert_ne!(
                input_offset % 147,
                0,
                "landing must expose a nonintegral 147:160 conversion phase"
            );
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for path in &self.files {
            let _ = std::fs::remove_file(path);
        }
        let _ = std::fs::remove_dir(&self.directory);
    }
}

fn run(command: &mut Command) -> Vec<u8> {
    let output = command.output().expect("FFmpeg fixture tool is available");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn pcm(path: &Path) -> Vec<f32> {
    let bytes = run(Command::new(ffmpeg_tools::tool("ffmpeg"))
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(path)
        .args([
            "-map",
            "0:a:0",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-c:a",
            "pcm_f32le",
            "-f",
            "f32le",
            "pipe:1",
        ]));
    assert_eq!(bytes.len() % 8, 0);
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect()
}
