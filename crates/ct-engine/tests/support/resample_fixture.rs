//! Owned generated PCM and independent conversion/segment placement references.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use ct_media::{AudioDecoder, AudioSettings, MediaWriter};
use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};

#[path = "../../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

pub const CUT_MS: i64 = 320;

pub struct Fixture {
    directory: PathBuf,
    files: Vec<PathBuf>,
    pub path: PathBuf,
    pub out_rate: u32,
    pub expected: Vec<f32>,
    pub segments: Vec<(i64, Vec<f32>)>,
}

impl Fixture {
    pub fn new(input: u32, output: u32, shift_ms: Option<i64>) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-converted-segments-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).unwrap();
        let mut fixture = Self {
            path: directory.join("full.wav"),
            directory,
            files: Vec::new(),
            out_rate: output,
            expected: Vec::new(),
            segments: Vec::new(),
        };
        let source: Vec<_> = (0..input)
            .flat_map(|index| {
                let value = 0.0625 + index as f32 / 4_194_304.0;
                [value, -value * 0.5]
            })
            .collect();
        let full = fixture.write_wave("full.wav", input, &source);
        let Some(shift_ms) = shift_ms else {
            fixture.expected = convert(&full, output);
            assert_eq!(fixture.expected.len(), output as usize * 2);
            fixture.segments.push((0, fixture.expected.clone()));
            return fixture;
        };
        let cut_in = (i64::from(input) * CUT_MS / 1000) as usize;
        let cut_out = i64::from(output) * CUT_MS / 1000;
        let shift_out = i64::from(output) * shift_ms / 1000;
        assert_eq!(i64::from(input) * CUT_MS % 1000, 0);
        assert_eq!(i64::from(output) * CUT_MS % 1000, 0);
        assert_eq!(i64::from(output) * shift_ms % 1000, 0);
        let first = fixture.write_wave("first.wav", input, &source[..cut_in * 2]);
        let second = fixture.write_wave("second.wav", input, &source[cut_in * 2..]);
        let first = convert(&first, output);
        let second = convert(&second, output);
        assert_eq!(first.len(), cut_out as usize * 2);
        assert_eq!(second.len(), (i64::from(output) - cut_out) as usize * 2);

        // Forty-millisecond packets place the cut exactly. A 20 ms overlap keeps
        // DTS increasing; a larger backwards jump would let the muxer repair it.
        let retimed = fixture.directory.join("retimed.mka");
        fixture.files.push(retimed.clone());
        let filter = format!(
            "asetnsamples=n={}:p=0,asetpts=PTS+gte(N\\,{cut_in})*{shift_ms}/1000/TB",
            input / 25
        );
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n", "-i"])
            .arg(&full)
            .args(["-map", "0:a:0", "-af"])
            .arg(filter)
            .args(["-c:a", "pcm_f32le"])
            .arg(&retimed)
            .status()
            .unwrap();
        assert!(status.success());
        let times = packet_millis(&retimed);
        assert_eq!(times.len(), 25);
        assert_eq!(times[7], 280);
        assert_eq!(times[8], CUT_MS + shift_ms);
        assert!(times.windows(2).all(|pair| pair[0] < pair[1]));

        // Retiming changes no stored sample; decoding at the source rate avoids
        // making the conversion under test its own fixture validation oracle.
        let mut decoder = AudioDecoder::open(&retimed, None, input, 2).unwrap();
        let mut payload = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            payload.extend(chunk.samples);
        }
        assert_eq!(payload.len(), source.len());
        assert!(payload.iter().zip(&source).all(|(a, b)| a == b));
        drop(decoder);
        fixture.path = retimed;
        fixture.expected = first.clone();
        if shift_out >= 0 {
            fixture
                .expected
                .resize((cut_out + shift_out) as usize * 2, 0.0);
            fixture.expected.extend_from_slice(&second);
        } else {
            fixture
                .expected
                .extend_from_slice(&second[(-shift_out) as usize * 2..]);
        }
        fixture.segments = vec![(0, first), (cut_out + shift_out, second)];
        fixture
    }

    fn write_wave(&mut self, name: &str, rate: u32, samples: &[f32]) -> PathBuf {
        let path = self.directory.join(name);
        self.files.push(path.clone());
        let settings = AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: rate,
            channels: 2,
            bitrate: None,
        };
        let mut writer = MediaWriter::create(&path, None, Some(&settings), &[]).unwrap();
        for block in samples.chunks(1024 * 2) {
            writer.write_audio(block).unwrap();
        }
        writer.finish().unwrap();
        path
    }

    pub fn project(&self, offset: usize) -> Project {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "generated".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let source_len = Time::from_samples((self.expected.len() / 2) as i64, self.out_rate);
        let source_in = Time::from_samples(offset as i64, self.out_rate);
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    source_len - source_in,
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(stream),
                    },
                    source_in,
                    Some(source_len),
                ),
            )
            .unwrap();
        project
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

fn convert(path: &Path, rate: u32) -> Vec<f32> {
    let output = Command::new(ffmpeg_tools::tool("ffmpeg"))
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(path)
        .args(["-map", "0:a:0", "-ar"])
        .arg(rate.to_string())
        .args(["-ac", "2", "-c:a", "pcm_f32le", "-f", "f32le", "pipe:1"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let (words, tail) = output.stdout.as_chunks::<4>();
    assert!(tail.is_empty());
    words.iter().map(|word| f32::from_le_bytes(*word)).collect()
}

fn packet_millis(path: &Path) -> Vec<i64> {
    let output = Command::new(ffmpeg_tools::tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_packets",
            "-show_streams",
            "-show_entries",
            "stream=time_base:packet=pts",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success());
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data["streams"][0]["time_base"], "1/1000");
    data["packets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|packet| packet["pts"].as_i64().unwrap())
        .collect()
}
