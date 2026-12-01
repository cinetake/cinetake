//! Opt-in cost/identity check: generated ten-minute AAC and PCM, no audio devices.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ct_media::{AudioDecoder, MediaError};
use ct_model::Time;

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

const RATE: u32 = 48_000;
const WINDOW: usize = 4096;
const CASES: [(&str, usize); 5] = [
    ("fresh_decoder_near_end", 590 * RATE as usize + 32),
    ("continue_forward", 591 * RATE as usize + 1600),
    ("backward", 120 * RATE as usize + 32),
    ("forward_after_backward", 121 * RATE as usize + 1600),
    ("repeat_near_end", 590 * RATE as usize + 32),
];

struct Fixtures {
    directory: PathBuf,
    files: Vec<PathBuf>,
}

impl Fixtures {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-coarse-seek-cost-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).unwrap();
        Self {
            directory,
            files: Vec::new(),
        }
    }

    fn generate(&mut self, codec: &str) -> PathBuf {
        let path = self.directory.join(format!("generated-{codec}.mka"));
        self.files.push(path.clone());
        let started = Instant::now();
        let mut command = Command::new(ffmpeg_tools::tool("ffmpeg"));
        command.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n", "-f", "lavfi", "-i",
            "aevalsrc=0.08*sin(2*PI*(431*t+0.001*t*t))|0.06*cos(2*PI*(613*t+0.0013*t*t)):s=48000:d=600",
            "-c:a", codec]);
        if codec == "aac" {
            command.args(["-b:a", "192k"]);
        }
        let status = command.arg(&path).status().unwrap();
        assert!(status.success(), "generated fixture encoding failed");
        let metadata = Command::new(ffmpeg_tools::tool("ffprobe"))
            .args([
                "-v",
                "error",
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=time_base",
                "-of",
                "default=noprint_wrappers=1:nokey=1",
            ])
            .arg(&path)
            .output()
            .unwrap();
        assert!(metadata.status.success());
        assert_eq!(String::from_utf8(metadata.stdout).unwrap().trim(), "1/1000");
        println!(
            "CT_SEEK_GENERATE,{codec},{:.3},{}",
            started.elapsed().as_secs_f64() * 1000.0,
            std::fs::metadata(&path).unwrap().len()
        );
        path
    }

    fn cleanup(mut self) {
        for path in self.files.drain(..) {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(&self.directory).unwrap();
    }
}

impl Drop for Fixtures {
    fn drop(&mut self) {
        for path in &self.files {
            let _ = std::fs::remove_file(path);
        }
        let _ = std::fs::remove_dir(&self.directory);
    }
}

/// Count the sequential payload, retaining only the small windows under test.
/// Container PTS and trim_before are intentionally absent from this reference.
fn references(
    path: &Path,
    codec: &str,
    rate: u32,
    cases: &[(&str, usize)],
) -> BTreeMap<usize, Vec<f32>> {
    let started = Instant::now();
    let mut decoder = AudioDecoder::open(path, None, rate, 2).unwrap();
    let mut windows: BTreeMap<_, Vec<f32>> = cases
        .iter()
        .map(|(_, target)| (*target, Vec::new()))
        .collect();
    let mut at = 0;
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        let frames = chunk.samples.len() / 2;
        for (&target, values) in &mut windows {
            let first = at.max(target);
            let last = (at + frames).min(target + WINDOW);
            if first < last {
                values.extend_from_slice(&chunk.samples[(first - at) * 2..(last - at) * 2]);
            }
        }
        at += frames;
    }
    assert!(windows.values().all(|values| values.len() == WINDOW * 2));
    println!(
        "CT_SEEK_REFERENCE,{codec},{:.3},{at}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    windows
}

fn window(decoder: &mut AudioDecoder, target: usize) -> (Vec<f32>, f64, Time) {
    let rate = decoder.sample_rate();
    let target = Time::from_samples(target as i64, rate);
    let mut samples = Vec::with_capacity(WINDOW * 2);
    let mut first_call = None;
    let mut first_pts = None;
    while samples.len() < WINDOW * 2 {
        let started = Instant::now();
        let mut chunk = decoder
            .next_chunk()
            .unwrap()
            .expect("fixture contains the requested window");
        first_call.get_or_insert(started.elapsed().as_secs_f64() * 1000.0);
        if !chunk.trim_before(target, rate, 2) {
            continue;
        }
        first_pts.get_or_insert(chunk.pts);
        samples.extend(chunk.samples);
    }
    samples.truncate(WINDOW * 2);
    (samples, first_call.unwrap(), first_pts.unwrap())
}

#[test]
#[ignore = "generates ten-minute fixtures and reports release seek costs"]
fn ten_minute_same_rate_coarse_seek_cost_and_sample_identity() {
    let mut fixtures = Fixtures::new();
    let mut failures = Vec::new();
    let mut interruption_failures = Vec::new();
    println!(
        "CT_SEEK_COLUMNS,codec,case,target_sample,seek_ms,first_next_chunk_ms,total_ms,mismatched_scalars,max_absolute_error,first_pts_sample"
    );
    for codec in ["aac", "pcm_f32le"] {
        let path = fixtures.generate(codec);
        // Reference generation warms OS file caches. This is a fresh-decoder
        // measurement, not a claim of cold-disk latency.
        let expected = references(&path, codec, RATE, &CASES);
        let mut decoder = AudioDecoder::open(&path, None, RATE, 2).unwrap();
        for (case, target) in CASES {
            let started = Instant::now();
            decoder
                .seek(Time::from_samples(target as i64, RATE))
                .unwrap();
            let seek_ms = started.elapsed().as_secs_f64() * 1000.0;
            let (actual, first_ms, first_pts) = window(&mut decoder, target);
            let total_ms = started.elapsed().as_secs_f64() * 1000.0;
            let reference = &expected[&target];
            let mismatches = actual.iter().zip(reference).filter(|(a, b)| a != b).count();
            let max_error = actual
                .iter()
                .zip(reference)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            println!(
                "CT_SEEK_RESULT,{codec},{case},{target},{seek_ms:.3},{first_ms:.3},{total_ms:.3},{mismatches},{max_error:.9},{}",
                first_pts.to_samples(RATE)
            );
            if mismatches != 0 || first_pts != Time::from_samples(target as i64, RATE) {
                failures.push((codec, case, target, mismatches, first_pts.to_samples(RATE)));
            }
        }
        drop(decoder);
        let mut decoder = AudioDecoder::open(&path, None, RATE, 2).unwrap();
        decoder
            .seek(Time::from_samples(CASES[0].1 as i64, RATE))
            .unwrap();
        let started = Instant::now();
        let mut checks = 0;
        let cancelled = matches!(
            decoder.next_chunk_interruptible(|| {
                checks += 1;
                checks > 64
            }),
            Err(MediaError::Cancelled)
        );
        println!(
            "CT_SEEK_INTERRUPT,{codec},{checks},{:.3}",
            started.elapsed().as_secs_f64() * 1000.0
        );
        if !cancelled || checks != 65 {
            interruption_failures.push((codec, checks));
        }
        let target = CASES[2].1;
        decoder
            .seek(Time::from_samples(target as i64, RATE))
            .unwrap();
        let (actual, _, pts) = window(&mut decoder, target);
        let mismatches = actual
            .iter()
            .zip(&expected[&target])
            .filter(|(a, b)| a != b)
            .count();
        if mismatches != 0 || pts != Time::from_samples(target as i64, RATE) {
            failures.push((
                codec,
                "interrupted_resume",
                target,
                mismatches,
                pts.to_samples(RATE),
            ));
        }
        drop(decoder);
    }
    fixtures.cleanup();
    assert!(
        interruption_failures.is_empty(),
        "unbounded interruption: {interruption_failures:?}"
    );
    assert!(
        failures.is_empty(),
        "seek sample-identity failures: {failures:?}"
    );
}

#[test]
#[ignore = "generates ten-minute converted PCM and reports counted seek costs"]
fn ten_minute_converted_seek_cost_interruption_and_sample_identity() {
    const OUT_RATE: u32 = 44_100;
    let cases = [
        ("fresh_near_end", 590 * OUT_RATE as usize + 32),
        ("backward", 120 * OUT_RATE as usize + 17),
        ("forward", 121 * OUT_RATE as usize + 999),
    ];
    let mut fixtures = Fixtures::new();
    let path = fixtures.generate("pcm_f32le");
    let expected = references(&path, "pcm_f32le_48k_to_44k1", OUT_RATE, &cases);
    let mut decoder = AudioDecoder::open(&path, None, OUT_RATE, 2).unwrap();
    let mut failures = Vec::new();
    for (name, target) in cases {
        let started = Instant::now();
        decoder
            .seek(Time::from_samples(target as i64, OUT_RATE))
            .unwrap();
        let (actual, first_ms, pts) = window(&mut decoder, target);
        let mismatches = actual
            .iter()
            .zip(&expected[&target])
            .filter(|(a, b)| a != b)
            .count();
        println!(
            "CT_CONVERTED_SEEK,{name},{target},{first_ms:.3},{:.3},{mismatches}",
            started.elapsed().as_secs_f64() * 1000.0
        );
        if mismatches != 0 || pts != Time::from_samples(target as i64, OUT_RATE) {
            failures.push((name, mismatches));
        }
    }
    drop(decoder);
    let mut decoder = AudioDecoder::open(&path, None, OUT_RATE, 2).unwrap();
    decoder
        .seek(Time::from_samples(cases[0].1 as i64, OUT_RATE))
        .unwrap();
    let mut checks = 0;
    let started = Instant::now();
    let cancelled = matches!(
        decoder.next_chunk_interruptible(|| {
            checks += 1;
            checks > 64
        }),
        Err(MediaError::Cancelled)
    );
    println!(
        "CT_CONVERTED_INTERRUPT,{checks},{:.3}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    let target = cases[1].1;
    decoder
        .seek(Time::from_samples(target as i64, OUT_RATE))
        .unwrap();
    let (actual, _, pts) = window(&mut decoder, target);
    let resumed = actual == expected[&target] && pts == Time::from_samples(target as i64, OUT_RATE);
    drop(decoder);
    fixtures.cleanup();
    assert!(
        failures.is_empty(),
        "converted seek mismatches: {failures:?}"
    );
    assert!(resumed, "converted resume changed the sample phase");
    assert!(
        cancelled && checks == 65,
        "counted conversion seek did not stop at its polling budget"
    );
}
