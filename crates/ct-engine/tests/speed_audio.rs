//! Clip audio at other speeds and pitches: the pitch is kept (or follows the speed
//! like a tape), the sound stays in sync with the timeline without drifting, and the
//! result is as deterministic as the rest of the mix.

use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use ct_audio::dsp::stretch::grain_size;
use ct_engine::audio_analysis::{AnalysisKey, AudioAnalysis, analyze};
use ct_engine::export::{ExportJob, ExportKind, export};
use ct_engine::mixer::{AudioChange, CHUNK_FRAMES, MixerCmd, OfflineMixer, audio_change, run};
use ct_media::AudioSettings;
use ct_model::audio::{Compressor, Leveling, NoiseRemoval, db_to_gain};
use ct_model::{Clip, ClipSource, FrameRate, MediaId, MediaItem, Project, Speed, Time};

const RATE: u32 = 48_000;

fn fixture_dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("speed-audio-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Moves a finished fixture into place (tests run in parallel: no test ever opens a
/// half-written one).
fn publish(tmp: &Path, out: &Path) {
    if std::fs::rename(tmp, out).is_err() {
        // Another test was faster (and may have the file open).
        let _ = std::fs::remove_file(tmp);
    }
}

fn private_name(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("tmp-{:?}-{name}", std::thread::current().id()).replace(['(', ')'], ""))
}

/// A file made by FFmpeg from `args`.
fn ffmpeg_fixture(name: &str, args: &[&str]) -> PathBuf {
    let dir = fixture_dir();
    let out = dir.join(name);
    if !out.exists() {
        let tmp = private_name(&dir, name);
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success());
        publish(&tmp, &out);
    }
    out
}

/// A sine tone at amplitude 1/8 (FFmpeg's default), `seconds` long.
fn tone(frequency: u32, seconds: u32) -> PathBuf {
    ffmpeg_fixture(
        &format!("tone-{frequency}-{seconds}.wav"),
        &[
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency={frequency}:sample_rate=48000:duration={seconds}"),
        ],
    )
}

/// A 16-bit stereo WAV at 48 kHz of `frames` frames, both channels `sample(i)`.
fn wav(name: &str, frames: usize, sample: impl Fn(usize) -> f64) -> PathBuf {
    let dir = fixture_dir();
    let out = dir.join(name);
    if !out.exists() {
        let data = (frames * 4) as u32;
        let mut bytes = Vec::with_capacity(44 + data as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&RATE.to_le_bytes());
        bytes.extend_from_slice(&(RATE * 4).to_le_bytes());
        bytes.extend_from_slice(&4_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for i in 0..frames {
            let s = (sample(i).clamp(-1.0, 1.0) * i16::MAX as f64).round() as i16;
            bytes.extend_from_slice(&s.to_le_bytes());
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        let tmp = private_name(&dir, name);
        std::fs::write(&tmp, bytes).unwrap();
        publish(&tmp, &out);
    }
    out
}

fn sine(frequency: f64, i: usize) -> f64 {
    (std::f64::consts::TAU * frequency * i as f64 / RATE as f64).sin()
}

/// Spacing of the bursts: about half a second, but no whole number of grain hops, so
/// that the bursts meet the stretch's grains at every phase.
const BURST_SPACING: f64 = 0.4973;

/// 50 ms bursts of 1 kHz at amplitude 1/2 every [`BURST_SPACING`] from 0.1 s on, 21 s
/// long.
fn bursts() -> PathBuf {
    wav("bursts-4973.wav", 21 * RATE as usize, |i| {
        let t = i as f64 / RATE as f64;
        let into = (t - 0.1).rem_euclid(BURST_SPACING);
        if t >= 0.1 && into < 0.05 {
            0.5 * sine(1_000.0, i)
        } else {
            0.0
        }
    })
}

/// Burst onsets in the source (seconds).
fn burst_onsets() -> Vec<f64> {
    (0..40).map(|k| 0.1 + BURST_SPACING * k as f64).collect()
}

/// A loud tone, one second of digital silence, and the tone again.
fn tone_gap_tone() -> PathBuf {
    wav("tone-gap-tone.wav", 3 * RATE as usize, |i| {
        if (RATE as usize..2 * RATE as usize).contains(&i) {
            0.0
        } else {
            0.9 * sine(1_000.0, i)
        }
    })
}

fn add_media(project: &mut Project, id: u64, path: PathBuf) -> MediaItem {
    let info = ct_media::probe(&path).unwrap();
    let item = MediaItem {
        id: MediaId(id),
        name: path.file_name().unwrap().to_string_lossy().into(),
        path,
        info,
        cursor: None,
        provenance: None,
    };
    project.media.push(item.clone());
    item
}

/// A clip playing `span` seconds of `item` from `source_in` at `speed`, starting at
/// `start` on the timeline.
fn clip(item: &MediaItem, start: f64, source_in: f64, span: f64, speed: f64) -> Clip {
    let speed = Speed::from_factor(speed);
    let mut clip = Clip::new(
        Time::from_seconds(start),
        Time::from_seconds(span),
        ClipSource::Media {
            media: item.id,
            video_stream: None,
            audio_stream: Some(item.info.audio[0].index),
        },
        Time::from_seconds(source_in),
        Some(item.info.duration),
    );
    clip.speed = speed;
    clip.duration = speed.timeline_len(Time::from_seconds(span)).unwrap();
    clip
}

/// A project with `clip` of `path` on track 0, changed by `edit`.
fn one_clip(
    path: PathBuf,
    (start, source_in, span, speed): (f64, f64, f64, f64),
    edit: impl FnOnce(&mut Clip),
) -> Project {
    let mut project = Project::default();
    let item = add_media(&mut project, 1, path);
    let mut c = clip(&item, start, source_in, span, speed);
    edit(&mut c);
    project.timeline.insert_clip(0, c).unwrap();
    project
}

/// Renders `seconds` from `from` in chunks of `chunk` frames.
fn render(mixer: &mut OfflineMixer, from: f64, seconds: f64, chunk: usize) -> Vec<f32> {
    let rate = mixer.sample_rate();
    let frames = (seconds * rate as f64).round() as usize;
    let start = Time::from_seconds(from).to_samples(rate);
    let mut out = vec![0.0f32; frames * 2];
    let mut done = 0;
    while done < frames {
        let count = chunk.min(frames - done);
        mixer.render(
            Time::from_samples(start + done as i64, rate),
            &mut out[done * 2..(done + count) * 2],
        );
        done += count;
    }
    out
}

fn mix(project: &Project, seconds: f64) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), RATE);
    render(&mut mixer, 0.0, seconds, 4_096)
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / samples.len().max(1) as f64).sqrt()
}

/// Interleaved frames `[from, to)` (sample indices).
fn frames(samples: &[f32], from: i64, to: i64) -> &[f32] {
    &samples[from as usize * 2..to as usize * 2]
}

/// Index of the first sample at or after `t`.
fn first_sample(t: Time) -> i64 {
    -(-t).to_samples(RATE)
}

/// The clip's samples `[first, end)` on the timeline.
fn sample_range(clip: &Clip) -> (i64, i64) {
    (first_sample(clip.start), first_sample(clip.end()))
}

/// In-place radix-2 FFT of `(re, im)` pairs (length a power of two).
fn fft(data: &mut [(f64, f64)]) {
    let n = data.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            data.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -std::f64::consts::TAU / len as f64;
        for chunk in data.chunks_mut(len) {
            for k in 0..len / 2 {
                let (s, c) = (angle * k as f64).sin_cos();
                let (a, b) = (chunk[k], chunk[k + len / 2]);
                let t = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                chunk[k] = (a.0 + t.0, a.1 + t.1);
                chunk[k + len / 2] = (a.0 - t.0, a.1 - t.1);
            }
        }
        len <<= 1;
    }
}

/// The strongest frequency (Hz) of the left channel: the peak of a Hann-windowed
/// spectrum over the longest power-of-two length, interpolated between bins.
fn dominant_frequency(samples: &[f32]) -> f64 {
    let left: Vec<f64> = samples.iter().step_by(2).map(|s| *s as f64).collect();
    let n = 1 << left.len().ilog2();
    let mut data: Vec<(f64, f64)> = left[..n]
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
            (s * w, 0.0)
        })
        .collect();
    fft(&mut data);
    let magnitude = |k: usize| {
        (data[k].0.powi(2) + data[k].1.powi(2))
            .sqrt()
            .max(1e-30)
            .ln()
    };
    let peak = (2..n / 2 - 1)
        .max_by(|a, b| magnitude(*a).total_cmp(&magnitude(*b)))
        .unwrap();
    let (a, b, c) = (magnitude(peak - 1), magnitude(peak), magnitude(peak + 1));
    let offset = 0.5 * (a - c) / (a - 2.0 * b + c);
    (peak as f64 + offset) * RATE as f64 / n as f64
}

/// Checks that the clip sounds exactly within its sample range: silent outside, and at
/// level in its first and last 5 ms.
fn sounds_exactly_within(out: &[f32], clip: &Clip, what: &str) {
    let (first, end) = sample_range(clip);
    let total = (out.len() / 2) as i64;
    assert!(
        frames(out, 0, first).iter().all(|s| *s == 0.0),
        "{what}: silent before"
    );
    assert!(
        frames(out, end, total).iter().all(|s| *s == 0.0),
        "{what}: silent after"
    );
    let level = rms(frames(out, first, end));
    let edge = (RATE / 200) as i64;
    let head = rms(frames(out, first, first + edge));
    let tail = rms(frames(out, end - edge, end));
    assert!(head > 0.3 * level, "{what}: starts at {head} of {level}");
    assert!(tail > 0.3 * level, "{what}: ends at {tail} of {level}");
}

#[test]
fn tones_keep_their_pitch_at_any_speed() {
    for speed in [0.1, 0.25, 0.5, 2.0, 4.0, 10.0] {
        // Two seconds on the timeline.
        let project = one_clip(tone(440, 30), (0.5, 1.0, 2.0 * speed, speed), |_| {});
        let clip = &project.timeline.tracks[0].clips[0];
        let out = mix(&project, 3.0);
        let (first, end) = sample_range(clip);
        let f = dominant_frequency(frames(&out, first + 4_800, end - 4_800));
        let tolerance = if speed == 0.1 || speed == 10.0 {
            0.02
        } else {
            0.01
        };
        assert!(
            (f / 440.0 - 1.0).abs() < tolerance,
            "{speed}×: {f} Hz instead of 440"
        );
        sounds_exactly_within(&out, clip, &format!("{speed}×"));
    }
}

#[test]
fn tape_mode_follows_the_speed() {
    for (speed, expected) in [(2.0, 880.0), (0.5, 220.0)] {
        let project = one_clip(tone(440, 30), (0.5, 1.0, 2.0 * speed, speed), |c| {
            c.audio.keep_pitch = false
        });
        let clip = &project.timeline.tracks[0].clips[0];
        let out = mix(&project, 3.0);
        let (first, end) = sample_range(clip);
        let f = dominant_frequency(frames(&out, first + 4_800, end - 4_800));
        assert!(
            (f / expected - 1.0).abs() < 0.005,
            "{speed}×: {f} Hz instead of {expected}"
        );
        sounds_exactly_within(&out, clip, &format!("tape {speed}×"));
    }
}

#[test]
fn semitones_shift_the_pitch_but_not_the_length() {
    let cases = [
        (12.0, 1.0, true, 880.0),
        (-12.0, 1.0, true, 220.0),
        (7.0, 1.0, true, 440.0 * 1.4983),
        (12.0, 2.0, true, 880.0),
        (-12.0, 1.0, false, 220.0),
    ];
    for (semitones, speed, keep_pitch, expected) in cases {
        let project = one_clip(tone(440, 30), (0.5, 1.0, 2.0 * speed, speed), |c| {
            c.audio.pitch = semitones;
            c.audio.keep_pitch = keep_pitch;
        });
        let clip = &project.timeline.tracks[0].clips[0];
        assert_eq!(clip.duration, Time::from_seconds(2.0), "the length stays");
        let out = mix(&project, 3.0);
        let (first, end) = sample_range(clip);
        let f = dominant_frequency(frames(&out, first + 4_800, end - 4_800));
        assert!(
            (f / expected - 1.0).abs() < 0.01,
            "{semitones:+} st at {speed}×: {f} Hz instead of {expected}"
        );
        sounds_exactly_within(&out, clip, &format!("{semitones:+} st at {speed}×"));
    }
}

#[test]
fn fast_tape_mode_does_not_alias() {
    // 3 kHz at ten times would be 30 kHz: above the output's Nyquist frequency, it is
    // filtered out instead of folding back to 18 kHz.
    let project = one_clip(tone(3_000, 30), (0.0, 1.0, 20.0, 10.0), |c| {
        c.audio.keep_pitch = false
    });
    let out = mix(&project, 2.0);
    let level = 20.0 * rms(frames(&out, 4_800, 91_200)).log10();
    assert!(level < -50.0, "{level} dBFS");
    // 1 kHz becomes 10 kHz and passes at its level (1/8 amplitude: −21 dBFS RMS).
    let project = one_clip(tone(1_000, 30), (0.0, 1.0, 20.0, 10.0), |c| {
        c.audio.keep_pitch = false
    });
    let out = mix(&project, 2.0);
    let level = 20.0 * rms(frames(&out, 4_800, 91_200)).log10();
    assert!((level + 21.07).abs() < 0.2, "{level} dBFS");
    let f = dominant_frequency(frames(&out, 4_800, 91_200));
    assert!((f / 10_000.0 - 1.0).abs() < 0.005, "{f} Hz");
}

/// One burst as heard: where its onset belongs on the timeline, and how far off (in
/// seconds) its onset and its end are, where it passes half its amplitude.
struct Burst {
    expected: f64,
    onset: f64,
    end: f64,
}

/// The bursts of a clip of [`bursts`] at `speed` starting at 1 s on the timeline,
/// without those not heard at all.
fn heard_bursts(speed: f64, keep_pitch: bool) -> Vec<Burst> {
    let start = 1.0;
    let project = one_clip(bursts(), (start, 0.0, 20.0, speed), |c| {
        c.audio.keep_pitch = keep_pitch
    });
    let out = mix(&project, start + 20.0 / speed + 0.5);
    let spacing = BURST_SPACING / speed;
    burst_onsets()
        .iter()
        .filter_map(|s| {
            let expected = start + s / speed;
            let from = ((expected - spacing / 2.0) * RATE as f64) as usize;
            let to = (((expected + spacing / 2.0) * RATE as f64) as usize).min(out.len() / 2);
            let first = (from..to).find(|i| out[i * 2].abs() > 0.25)?;
            let last = (from..to).rev().find(|i| out[i * 2].abs() > 0.25)?;
            Some(Burst {
                expected,
                onset: first as f64 / RATE as f64 - expected,
                end: last as f64 / RATE as f64 - (expected + 0.05 / speed),
            })
        })
        .collect()
}

/// How much the onset errors change over the clip (the trend of a linear fit).
fn drift(bursts: &[Burst]) -> f64 {
    let n = bursts.len() as f64;
    let mx = bursts.iter().map(|b| b.expected).sum::<f64>() / n;
    let my = bursts.iter().map(|b| b.onset).sum::<f64>() / n;
    let slope = bursts
        .iter()
        .map(|b| (b.expected - mx) * (b.onset - my))
        .sum::<f64>()
        / bursts
            .iter()
            .map(|b| (b.expected - mx).powi(2))
            .sum::<f64>();
    slope * (bursts[bursts.len() - 1].expected - bursts[0].expected)
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = values.fold((0.0, 0.0), |(s, n), v| (s + v, n + 1.0));
    sum / n
}

#[test]
fn bursts_stay_in_sync_without_drift() {
    for speed in [0.5, 2.0, 4.0] {
        let heard = heard_bursts(speed, true);
        if speed <= 2.0 {
            assert_eq!(heard.len(), 40, "{speed}×: every burst is heard");
        } else {
            // A grain reads 80 ms of every 160 ms of media: a burst may fall between
            // two grains (or onto a grain's faint edge) and be skipped.
            assert!(heard.len() >= 20, "{speed}×: {} bursts heard", heard.len());
        }
        // Each onset within the largest momentary offset of the stretch (in media
        // time), plus a millisecond for the detection.
        let (grain, tolerance) = grain_size(speed, RATE);
        let hop = grain as f64 / 2.0 / RATE as f64;
        let bound = hop * (speed - 1.0).abs() + tolerance as f64 / RATE as f64;
        for (k, b) in heard.iter().enumerate() {
            assert!(
                b.onset.abs() * speed <= bound + 0.001 * speed,
                "{speed}×: burst {k} off by {:.1} ms (bound {:.1} ms of media)",
                b.onset * 1000.0,
                bound * 1000.0
            );
        }
        // On average the bursts are where they belong. Slowed down, each stretch of
        // media plays in several overlapping grains, so a burst gets longer: its onset
        // comes early and its end late, by up to a hop each.
        let centre = mean(heard.iter().map(|b| ((b.onset + b.end) / 2.0).abs()));
        let onset = mean(heard.iter().map(|b| b.onset.abs()));
        if speed <= 2.0 {
            assert!(centre <= 0.010, "{speed}×: centres off by {centre}");
            let limit = if speed < 1.0 { hop } else { 0.010 };
            assert!(onset <= limit, "{speed}×: onsets off by {onset}");
        }
        let drift = drift(&heard);
        assert!(drift.abs() < 0.005, "{speed}×: drifts by {drift}");
    }
    // Like a tape, every burst comes exactly when it should.
    for speed in [0.5, 3.0] {
        let heard = heard_bursts(speed, false);
        assert_eq!(heard.len(), 40);
        for b in &heard {
            assert!(
                b.onset.abs() < 0.001 && b.end.abs() < 0.001,
                "{speed}× tape"
            );
        }
    }
}

/// Clips at several speeds and pitches, with effects, on three tracks.
fn retimed_project() -> Project {
    let mut project = Project::default();
    let voice = add_media(&mut project, 1, tone(523, 30));
    let music = add_media(&mut project, 2, tone(220, 30));
    project
        .timeline
        .insert_clip(0, clip(&voice, 0.1, 0.3, 1.0, 0.5))
        .unwrap();
    let mut fast = clip(&voice, 2.2, 2.0, 2.0, 2.0);
    fast.audio.keep_pitch = false;
    fast.audio.fade_in = Time::from_seconds(0.1);
    project.timeline.insert_clip(0, fast).unwrap();
    project.timeline.add_track(1);
    let mut pitched = clip(&music, 0.25, 1.0, 2.5, 1.0);
    pitched.audio.pitch = 5.0;
    pitched.audio.effects.noise_removal = Some(NoiseRemoval { amount: 0.4 });
    pitched.audio.effects.compressor = Some(Compressor::default());
    project.timeline.insert_clip(1, pitched).unwrap();
    project.timeline.add_track(2);
    let mut both = clip(&music, 0.7, 5.0, 8.0, 3.7);
    both.audio.pitch = -3.5;
    both.audio.keep_pitch = false;
    project.timeline.insert_clip(2, both).unwrap();
    project
}

#[test]
fn retimed_output_does_not_depend_on_the_chunk_size() {
    let project = retimed_project();
    for rate in [48_000, 44_100] {
        let render_with = |chunk| {
            let mut mixer = OfflineMixer::new(Arc::new(project.clone()), rate);
            render(&mut mixer, 0.0, 3.4, chunk)
        };
        let live = render_with(480);
        assert!(rms(&live) > 0.05, "audible at {rate} Hz");
        for chunk in [1_013, 4_096] {
            assert!(
                render_with(chunk) == live,
                "chunks of {chunk} at {rate} Hz differ"
            );
        }
    }
}

#[test]
fn export_equals_playback() {
    let project = retimed_project();
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("export-out")
        .join("retimed.wav");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&path);
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, Time::from_seconds(3.4)),
        size: [320, 180],
        frame_rate: FrameRate::FPS_30,
        kind: ExportKind::Audio(AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: RATE,
            channels: 2,
            bitrate: None,
        }),
        chapters: false,
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Wav,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    export(&project, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
    let mut decoder = ct_media::AudioDecoder::open(&path, None, RATE, 2).unwrap();
    let mut exported = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        exported.extend(chunk.samples);
    }
    let mut playback = OfflineMixer::for_playback(Arc::new(project), RATE);
    let played = render(&mut playback, 0.0, 3.4, ct_engine::mixer::CHUNK_FRAMES);
    assert_eq!(exported.len(), played.len());
    assert!(rms(&played) > 0.05, "audible");
    assert!(exported == played, "the export sounds like playback");
}

#[test]
fn a_pitch_change_while_playing_changes_only_that_clip() {
    // A retimed clip (silenced, so the mix is the other clip alone) and a clip with
    // stateful effects. Changing the first one's pitch while playing leaves the other
    // one playing on: the mix stays exactly that of no change at all.
    let project = |semitones: f32| {
        let mut project = Project::default();
        let voice = add_media(&mut project, 1, tone(440, 30));
        let mut retimed = clip(&voice, 0.0, 0.0, 3.0, 1.25);
        retimed.audio.pitch = semitones;
        retimed.audio.volume.value = 0.0;
        project.timeline.insert_clip(0, retimed).unwrap();
        project.timeline.add_track(1);
        let mut steady = clip(&voice, 0.0, 0.0, 3.0, 1.0);
        steady.audio.effects.noise_removal = Some(NoiseRemoval { amount: 0.5 });
        steady.audio.effects.compressor = Some(Compressor {
            threshold_db: -30.0,
            ..Default::default()
        });
        project.timeline.insert_clip(1, steady).unwrap();
        Arc::new(project)
    };
    let mut continuous = OfflineMixer::new(project(3.0), RATE);
    let expected = render(&mut continuous, 0.0, 2.0, 480);
    let mut mixer = OfflineMixer::new(project(3.0), RATE);
    let mut played = render(&mut mixer, 0.0, 1.0, 480);
    let changed = project(-5.0);
    assert_eq!(
        audio_change(mixer.project(), &changed),
        AudioChange::Settings
    );
    mixer.update_project(changed);
    played.extend(render(&mut mixer, 1.0, 1.0, 480));
    assert!(played == expected, "the other clip plays on undisturbed");

    // The changed clip itself plays at its new pitch right away.
    let alone = |semitones: f32| {
        let mut p = (*project(semitones)).clone();
        p.timeline.tracks[0].clips[0].audio.volume.value = 1.0;
        p.timeline.tracks[1].muted = true;
        Arc::new(p)
    };
    let mut mixer = OfflineMixer::new(alone(3.0), RATE);
    render(&mut mixer, 0.0, 1.0, 480);
    mixer.update_project(alone(-5.0));
    let after = render(&mut mixer, 1.0, 1.5, 480);
    let f = dominant_frequency(&after[4_800..]);
    let expected = 440.0 * 2f64.powf(-5.0 / 12.0);
    assert!(
        (f / expected - 1.0).abs() < 0.01,
        "{f} Hz instead of {expected}"
    );
}

/// A 220 Hz sine at amplitude 1/2, 10 s: smooth enough for any click to stand out.
fn low_tone() -> PathBuf {
    wav("sine-220-half.wav", 10 * RATE as usize, |i| {
        0.5 * sine(220.0, i)
    })
}

/// How sharply the left channel bends within `radius` frames of frame `at`: the
/// largest second difference `|x[n+1] − 2·x[n] + x[n−1]|`. A click is a spike in it.
fn bend(out: &[f32], at: i64, radius: i64) -> f32 {
    let x = |n: i64| out[n as usize * 2];
    (at - radius..at + radius)
        .map(|n| (x(n + 1) - 2.0 * x(n) + x(n - 1)).abs())
        .fold(0.0, f32::max)
}

/// The timeline from 0 to `seconds` as playback renders it from `from` on (in chunks
/// of [`ct_engine::mixer::CHUNK_FRAMES`], measuring in the background); silent before
/// `from`.
fn play(project: &Project, from: f64, seconds: f64) -> Vec<f32> {
    let mut mixer = OfflineMixer::for_playback(Arc::new(project.clone()), RATE);
    let skipped = Time::from_seconds(from).to_samples(RATE) as usize;
    let mut out = vec![0.0f32; skipped * 2];
    out.extend(render(
        &mut mixer,
        from,
        seconds - from,
        ct_engine::mixer::CHUNK_FRAMES,
    ));
    out
}

#[test]
fn split_clips_sound_like_the_whole_clip() {
    // The parts of a split clip continue each other: at any speed and pitch they sound
    // exactly like the clip they were cut from, right at the cut too (no click),
    // exported and played, also when playback starts in either part.
    let settings = [
        (1.0, 0.0, true),
        (0.5, 0.0, true),
        (0.75, 0.0, true),
        (2.0, 0.0, true),
        (0.5, 0.0, false),
        (1.5, 0.0, false),
        (1.0, 3.0, true),
        (2.0, -4.0, false),
    ];
    for (speed, semitones, keep_pitch) in settings {
        let whole = one_clip(low_tone(), (0.25, 0.5, 3.0, speed), |c| {
            c.audio.pitch = semitones;
            c.audio.keep_pitch = keep_pitch;
        });
        let what = format!("{speed}× {semitones:+} st keep {keep_pitch}");
        let clip = whole.timeline.tracks[0].clips[0].clone();
        let seconds = clip.end().as_seconds().min(2.5);
        let (from, to) = (clip.start.as_seconds() + 0.1, seconds - 0.1);
        let (exported, played) = (mix(&whole, seconds), play(&whole, 0.6, seconds));
        for k in 0..4 {
            // Between samples and frames, at four places.
            let cut = Time::from_seconds(from + (to - from) * (k as f64 + 0.37) / 4.0);
            let mut split = whole.clone();
            split.timeline.split(&[clip.id], cut).unwrap();
            assert_eq!(split.timeline.tracks[0].clips.len(), 2);
            let at = first_sample(cut);
            let parts = mix(&split, seconds);
            assert!(
                parts == exported,
                "{what}, cut at {cut:?}, exported: the waveform bends by {} at the cut, by {} unsplit",
                bend(&parts, at, 50),
                bend(&exported, at, 50)
            );
            let parts = play(&split, 0.6, seconds);
            assert!(
                parts == played,
                "{what}, cut at {cut:?}, played: the waveform bends by {} at the cut, by {} unsplit",
                bend(&parts, at, 50),
                bend(&played, at, 50)
            );
        }
    }
}

#[test]
fn speed_range_joints_cross_over_without_a_click() {
    // Speed of Range cuts one recording into parts at other speeds. They cannot
    // continue each other's sound: where they meet they cross over within a few
    // milliseconds instead of cutting hard, exported and played.
    let s = Time::from_seconds;
    for (factor, keep_pitch) in [(2.0, true), (0.5, true), (2.0, false), (0.5, false)] {
        let mut project = one_clip(low_tone(), (0.0, 0.5, 4.0, 1.0), |c| {
            c.audio.keep_pitch = keep_pitch
        });
        let range = project
            .timeline
            .speed_range(
                s(0.8123),
                s(1.3471),
                Speed::from_factor(factor),
                Some(FrameRate::FPS_30),
                None,
            )
            .unwrap();
        assert_eq!(project.timeline.tracks[0].clips.len(), 3);
        let seconds = range.1.as_seconds() + 0.5;
        let middle = first_sample(s((range.0.as_seconds() + range.1.as_seconds()) / 2.0));
        for (out, how) in [
            (mix(&project, seconds), "exported"),
            (play(&project, 0.5, seconds), "played"),
        ] {
            // The sound itself bends at most this much (its highest pitch: tape mode at
            // twice the speed), and so may the joints, give or take the crossover.
            let steady = bend(&out, middle, 2_000);
            for joint in [range.0, range.1] {
                let at = first_sample(joint);
                let sharpest = bend(&out, at, 50);
                assert!(
                    sharpest <= 2.0 * steady + 1e-3,
                    "{factor}× keep {keep_pitch}, {how}: bends by {sharpest} at {joint:?} ({steady} inside)"
                );
            }
        }
    }
    // The parts of a split clip retimed one by one on the frame grid: their media
    // ranges meet only about where they continue each other. They fade out and in on
    // their own sides of the cut, also without a click.
    for (left, right, keep_pitch) in [(1.37, 0.61, true), (2.0, 1.5, false), (0.5, 3.0, true)] {
        let mut project = one_clip(low_tone(), (0.0, 0.5, 4.0, 1.0), |c| {
            c.audio.keep_pitch = keep_pitch
        });
        let id = project.timeline.tracks[0].clips[0].id;
        let second = project.timeline.split(&[id], s(1.234_567)).unwrap()[0];
        for (id, factor) in [(id, left), (second, right)] {
            project
                .timeline
                .set_speed(&[id], Speed::from_factor(factor), Some(FrameRate::FPS_30))
                .unwrap();
        }
        let clips = &project.timeline.tracks[0].clips;
        assert_ne!(clips[0].source_out(), clips[1].source_in);
        let at = first_sample(clips[1].start);
        let seconds = clips[1].start.as_seconds() + 0.5;
        for (out, how) in [
            (mix(&project, seconds), "exported"),
            (play(&project, 0.5, seconds), "played"),
        ] {
            let steady = bend(&out, at - 6_000, 2_000).max(bend(&out, at + 12_000, 2_000));
            let sharpest = bend(&out, at, 200);
            assert!(
                sharpest <= 2.0 * steady + 1e-3,
                "{left}× then {right}× keep {keep_pitch}, {how}: bends by {sharpest} at the cut \
                 ({steady} elsewhere)"
            );
        }
    }
}

#[test]
fn speed_range_joints_next_to_a_split_cross_over_without_a_click() {
    // A recording split a few milliseconds of media after where a range starts (or
    // before where it ends), the range played ten times as fast: the part of it inside
    // the range lasts less than the crossover (1.2 ms), or too little to be a clip
    // (0.95 ms). Every joint still crosses over without a click, exported and played.
    let s = Time::from_seconds;
    for split in [2.012, 2.0095, 3.988, 3.9905] {
        let mut project = one_clip(low_tone(), (0.0, 0.0, 9.0, 1.0), |_| {});
        project.settings.frame_rate = FrameRate::FPS_60;
        let id = project.timeline.tracks[0].clips[0].id;
        project.timeline.split(&[id], s(split)).unwrap();
        let range = project
            .timeline
            .speed_range(
                s(2.0),
                s(4.0),
                Speed::from_factor(10.0),
                Some(FrameRate::FPS_60),
                None,
            )
            .unwrap();
        let clips = &project.timeline.tracks[0].clips;
        let seconds = range.1.as_seconds() + 0.5;
        let middle = first_sample(s((range.0.as_seconds() + range.1.as_seconds()) / 2.0));
        for (out, how) in [
            (mix(&project, seconds), "exported"),
            (play(&project, 1.5, seconds), "played"),
        ] {
            let steady = bend(&out, middle, 2_000).max(bend(&out, first_sample(s(1.0)), 2_000));
            for clip in &clips[1..] {
                let at = first_sample(clip.start);
                let sharpest = bend(&out, at, 50);
                assert!(
                    sharpest <= 2.0 * steady + 1e-3,
                    "split at {split}, {how}: bends by {sharpest} at {:?} ({steady} steady)",
                    clip.start
                );
            }
        }
    }
}

#[test]
fn pitch_changes_while_playing_glide_without_a_click() {
    // A pitch dragged while playing: each new pitch takes over where the clip is,
    // gliding over from the old one, so the waveform never jumps.
    let project = |semitones: f32| {
        Arc::new(one_clip(low_tone(), (0.0, 0.5, 4.0, 1.0), |c| {
            c.audio.pitch = semitones
        }))
    };
    for (start, step) in [(0.0, 0.1), (2.0, -0.5), (-1.0, 0.25)] {
        let mut mixer = OfflineMixer::for_playback(project(start), RATE);
        let mut out = render(&mut mixer, 0.0, 0.2, 480);
        for k in 1..=24 {
            mixer.update_project(project(start + step * k as f32));
            let from = out.len() as f64 / 2.0 / RATE as f64;
            out.extend(render(&mut mixer, from, 0.02, 480));
        }
        // At its highest pitch the tone bends by about this much.
        let highest = 220.0 * 2f64.powf(start.max(start + step * 24.0) as f64 / 12.0);
        let steady = 0.5 * (std::f64::consts::TAU * highest / RATE as f64).powi(2);
        let sharpest = bend(&out, (out.len() / 4) as i64, (out.len() / 4) as i64 - 1_000);
        assert!(
            (sharpest as f64) < 2.0 * steady + 1e-3,
            "from {start:+} st in steps of {step:+}: bends by {sharpest} ({steady} steady)"
        );
    }
}

/// A tone over a constant offset, 120 s: played back, a frame of exact zeros can only
/// be a gap in the output.
fn offset_tone() -> PathBuf {
    wav("offset-tone-120.wav", 120 * RATE as usize, |i| {
        0.3 + 0.1 * (i as f64 * 0.0573).sin()
    })
}

#[test]
fn dragging_the_pitch_while_playing_never_starves_the_output() {
    // Dragging the pitch slider during playback sends some 60 edits a second. The
    // mixer thread takes each over where it is, without opening the file again, and
    // stays ahead of the device: not one frame of the output goes silent.
    for (speed, keep_pitch) in [(1.0, true), (2.0, true), (4.0, false)] {
        let base = one_clip(offset_tone(), (0.0, 0.0, 100.0, speed), |c| {
            c.audio.keep_pitch = keep_pitch;
            c.audio.pitch = 0.05;
        });
        let dragged = |step: usize| {
            let mut project = base.clone();
            project.timeline.tracks[0].clips[0].audio.pitch = 0.05 + 0.1 * (step % 100) as f32;
            Arc::new(project)
        };
        // The mixer alone: 2 s of output with an edit every 800 frames, much faster
        // than real time (in CPU time, which other work on the machine does not
        // inflate).
        let mut mixer = OfflineMixer::for_playback(Arc::new(base.clone()), RATE);
        let mut buffer = vec![0.0f32; CHUNK_FRAMES * 2];
        let started = thread_cpu_time();
        for chunk in 0..200 {
            if chunk * 3 % 5 == 0 {
                mixer.update_project(dragged(chunk));
            }
            let at = Time::from_samples((chunk * CHUNK_FRAMES) as i64, RATE);
            mixer.render(at, &mut buffer);
        }
        let cost = (thread_cpu_time() - started).as_secs_f64() / 2.0;
        assert!(
            cost < 0.5,
            "{speed}× keep {keep_pitch}: {:.0} % of real time",
            cost * 100.0
        );

        // The mixer thread feeding a device that plays 10 ms every 10 ms.
        let (output, sink, mut device) = ct_audio::manual_output(RATE);
        let (commands, receiver) = crossbeam_channel::unbounded();
        let project = Arc::new(base.clone());
        let thread = std::thread::spawn(move || {
            run(project, Time::ZERO, sink, receiver);
            thread_cpu_time()
        });
        // Playing starts with a full output buffer (on a busy machine, opening the file
        // alone can take longer than half a second).
        let opening = Instant::now();
        while device.ready_frames() + CHUNK_FRAMES <= device.capacity_frames() {
            assert!(
                opening.elapsed() < Duration::from_secs(20),
                "the mixer never filled the output buffer"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        output.set_paused(false);
        // 2 s of playing with 60 edits a second. Pulls and edits are due at fixed
        // times from the start; when this thread wakes up late, it catches up on both
        // in their order, so the device takes as much audio and the mixer gets as many
        // edits as in real time.
        let (mut silent, mut underruns, mut pulls, mut edits) = (0, 0, 0, 0);
        let started = Instant::now();
        while pulls < 200 {
            let now = Instant::now();
            loop {
                let pull_due = started + Duration::from_millis(10) * pulls;
                let edit_due = started + Duration::from_micros(16_667) * edits;
                if pull_due.min(edit_due) > now {
                    break;
                }
                if pull_due <= edit_due {
                    if device.ready_frames() < CHUNK_FRAMES {
                        underruns += 1;
                    }
                    device.pull(&mut buffer);
                    silent += buffer
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .filter(|f| f[0] == 0.0)
                        .count();
                    pulls += 1;
                    if pulls == 200 {
                        break;
                    }
                } else {
                    edits += 1;
                    commands
                        .send(MixerCmd::Project(dragged(edits as usize), Time::ZERO))
                        .unwrap();
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let wall = started.elapsed();
        commands.send(MixerCmd::Quit).unwrap();
        let mixer_cpu = thread.join().unwrap();
        assert!(edits >= 100, "{edits} edits");
        assert_eq!(
            silent,
            0,
            "{speed}× keep {keep_pitch}: {silent} of {} frames silent while dragging, \
             {underruns} of {pulls} pulls found less than 10 ms buffered (the mixer alone \
             takes {:.0} % of real time; its thread used {:.0} % of a core for {wall:?})",
            pulls as usize * CHUNK_FRAMES,
            cost * 100.0,
            mixer_cpu.as_secs_f64() / opening.elapsed().as_secs_f64() * 100.0
        );
    }
}

#[test]
fn clips_never_hear_beyond_their_media_range() {
    // A clip of the silent second between two loud ones stays silent at any speed and
    // pitch: no grain or filter reaches across its edges.
    let settings = [
        (0.5, 0.0, true),
        (2.0, 0.0, true),
        (0.5, 0.0, false),
        (3.0, 0.0, false),
        (1.0, 7.0, true),
        (0.3, -4.0, false),
        (10.0, 0.0, true),
    ];
    for (speed, semitones, keep_pitch) in settings {
        let project = one_clip(tone_gap_tone(), (0.2, 1.0, 1.0, speed), |c| {
            c.audio.pitch = semitones;
            c.audio.keep_pitch = keep_pitch;
        });
        let clip = &project.timeline.tracks[0].clips[0];
        let out = mix(&project, 0.4 + clip.duration.as_seconds());
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert_eq!(peak, 0.0, "{speed}× {semitones:+} st keep {keep_pitch}");
    }
    // ... while the same clip moved over the loud part does sound.
    let project = one_clip(tone_gap_tone(), (0.2, 0.5, 1.0, 2.0), |_| {});
    assert!(rms(&mix(&project, 1.0)) > 0.1);
}

#[test]
fn joints_never_hear_what_was_trimmed_off() {
    // Clips meet that do not play on in one recording: whatever their speeds, neither
    // plays any of its media beyond its in and out points there, as at normal speed.
    // A click lies just outside one of them: before the right clip's in point or after
    // the left clip's out point (the other clip playing other media), or in a stretch
    // of one recording cut out between them. It must stay unheard.
    let click_at = 2 * RATE as usize;
    let click = wav("click-at-2s.wav", 4 * RATE as usize, |i| {
        if (click_at..click_at + RATE as usize / 1_000).contains(&i) {
            0.9
        } else {
            0.0
        }
    });
    let quiet = wav("silence-4s.wav", 4 * RATE as usize, |_| 0.0);
    let settings = [
        ((1.25, true), (1.0, true)),
        ((1.0, true), (1.5, false)),
        ((1.5, false), (1.0, true)),
        ((1.0, true), (1.25, true)),
        ((1.0, true), (1.0, true)),
    ];
    let places = [
        "before the right clip's in point",
        "after the left clip's out point",
        "in the stretch cut out between them",
    ];
    for ((left_speed, left_keep), (right_speed, right_keep)) in settings {
        for gap in [0.0005, 0.002] {
            for place in places {
                let mut project = Project::default();
                let quiet = add_media(&mut project, 1, quiet.clone());
                let click = add_media(&mut project, 2, click.clone());
                // The left clip's range ends `gap` before the click, the right one's
                // starts `gap` after it (34 ms later in the cut-out stretch: more than
                // a frame's worth of media).
                let span = 0.5 * left_speed;
                let mut left = if place == places[0] {
                    clip(&quiet, 0.0, 0.5, span, left_speed)
                } else {
                    clip(&click, 0.0, 2.0 - gap - span, span, left_speed)
                };
                left.audio.keep_pitch = left_keep;
                let mut right = if place == places[1] {
                    clip(&quiet, 0.0, 0.5, 0.5, right_speed)
                } else {
                    let cut = if place == places[2] { 0.034 } else { 0.0 };
                    clip(&click, 0.0, 2.001 + cut + gap, 0.5, right_speed)
                };
                right.start = left.end();
                right.audio.keep_pitch = right_keep;
                let end = right.end().as_seconds() + 0.1;
                project.timeline.insert_clip(0, left).unwrap();
                project.timeline.insert_clip(0, right).unwrap();
                for (out, how) in [
                    (mix(&project, end), "exported"),
                    (play(&project, 0.2, end), "played"),
                ] {
                    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                    assert_eq!(
                        peak,
                        0.0,
                        "{left_speed}× keep {left_keep} then {right_speed}× keep {right_keep},                          a click {} ms {place}, {how}",
                        gap * 1e3,
                    );
                }
            }
        }
    }
    // One recording with a frame or two (at 30 fps) deleted where the click is, and
    // then retimed with Speed of Range: at a high speed that is no more media than
    // fitting the parts' lengths to the frame grid may move their ends by.
    let grid = FrameRate::FPS_30;
    for (factor, keep_pitch) in [(2.0, false), (4.0, false), (10.0, false), (4.0, true)] {
        for frames_cut in [1, 2] {
            let mut project = Project::default();
            let click = add_media(&mut project, 1, click.clone());
            // Media 1 s to 3 s from the start: the click at frame 30.
            let mut whole = clip(&click, 0.0, 1.0, 2.0, 1.0);
            whole.audio.keep_pitch = keep_pitch;
            let id = project.timeline.insert_clip(0, whole).unwrap();
            let middle = project
                .timeline
                .split(&[id], grid.time_of_frame(30))
                .unwrap()[0];
            project
                .timeline
                .split(&[middle], grid.time_of_frame(30 + frames_cut))
                .unwrap();
            project.timeline.ripple_delete_clips(&[middle]).unwrap();
            let end = project.timeline.tracks[0].clips[1].end();
            let (_, end) = project
                .timeline
                .speed_range(
                    Time::ZERO,
                    end,
                    Speed::from_factor(factor),
                    Some(grid),
                    None,
                )
                .unwrap();
            let seconds = end.as_seconds() + 0.1;
            for (out, how) in [
                (mix(&project, seconds), "exported"),
                (play(&project, 0.0, seconds), "played"),
            ] {
                let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                assert_eq!(
                    peak, 0.0,
                    "{frames_cut} frame(s) cut out, then {factor}× keep {keep_pitch}, {how}"
                );
            }
        }
    }
}

#[test]
fn a_neighbours_gain_changed_while_playing_is_taken_over() {
    // The right part of a split clip at twice the speed is leveled to -30 LUFS: the left
    // one crosses over into it at that gain. Leveling taken off the right part while
    // the left one plays, the two continue each other again, and the right part plays
    // at the tone's own level from the cut on.
    let mut project = one_clip(low_tone(), (0.0, 0.5, 2.0, 2.0), |c| {
        c.audio.keep_pitch = true
    });
    let id = project.timeline.tracks[0].clips[0].id;
    let cut = Time::from_seconds(0.5);
    project.timeline.split(&[id], cut).unwrap();
    project.timeline.tracks[0].clips[1].audio.effects.leveling =
        Some(Leveling { target_lufs: -30.0 });
    let mut mixer = OfflineMixer::for_playback(Arc::new(project.clone()), RATE);
    mix(&project, 1.0); // Measured before playing.
    let mut out = render(&mut mixer, 0.0, 0.3, CHUNK_FRAMES);
    project.timeline.tracks[0].clips[1].audio.effects.leveling = None;
    mixer.update_project(Arc::new(project.clone()));
    out.extend(render(&mut mixer, 0.3, 0.7, CHUNK_FRAMES));
    let at = first_sample(cut);
    let tone = 20.0 * (0.5 / 2f64.sqrt()).log10();
    for k in 0..10 {
        let from = at + k * RATE as i64 / 50;
        let level = 20.0 * rms(frames(&out, from, from + RATE as i64 / 50)).log10();
        assert!(
            (level - tone).abs() < 1.0,
            "{} ms after the cut: {level:.1} dBFS instead of {tone:.1}",
            k * 20
        );
    }
}

/// A 220 Hz tone, quiet (−33 dBFS) up to 4 s and loud (−9 dBFS) from there on, 8 s.
fn quiet_then_loud() -> PathBuf {
    wav("quiet-then-loud-220.wav", 8 * RATE as usize, |i| {
        let amplitude = if i < 4 * RATE as usize { 0.03 } else { 0.5 };
        amplitude * sine(220.0, i)
    })
}

#[test]
fn split_parts_play_at_their_own_level_from_the_cut() {
    // Every part of a split clip is leveled on its own media range, and may have a
    // leveling target of its own. At any speed each part plays at its own level up to
    // the cut and from it on (outside the few milliseconds where retimed parts cross
    // over), exported and played, as at normal speed, and never peaks above the louder
    // one: none plays the other's media at its own gain (a recording that gets 24 dB
    // louder where it is split, leveled alike), and none plays its own media at the
    // other's gain (a steady tone leveled to -30 LUFS, then to -16).
    for (speed, keep_pitch) in [
        (1.0, true),
        (2.0, true),
        (2.0, false),
        (0.5, true),
        (0.25, true),
    ] {
        for (path, targets) in [
            (quiet_then_loud(), (-16.0, -16.0)),
            (low_tone(), (-30.0, -16.0)),
        ] {
            // Media 3.4 s to 4.6 s, split where it plays media 4 s.
            let mut project = one_clip(path, (0.0, 3.4, 1.2, speed), |c| {
                c.audio.keep_pitch = keep_pitch;
                c.audio.effects.leveling = Some(Leveling {
                    target_lufs: targets.0,
                });
            });
            let id = project.timeline.tracks[0].clips[0].id;
            let cut = Time::from_seconds(0.6 / speed);
            let right = project.timeline.split(&[id], cut).unwrap()[0];
            let index = project.timeline.find(right).unwrap().index;
            project.timeline.tracks[0].clips[index]
                .audio
                .effects
                .leveling = Some(Leveling {
                target_lufs: targets.1,
            });
            let what = format!("{speed}× keep {keep_pitch}, leveled to {targets:?}");
            let at = first_sample(cut);
            let end = sample_range(&project.timeline.tracks[0].clips[1]).1;
            let seconds = end as f64 / RATE as f64 + 0.05;
            // Level (dBFS) and peak of the 20 ms from timeline sample `from` on.
            let window = RATE as i64 / 50;
            let level =
                |out: &[f32], from: i64| 20.0 * rms(frames(out, from, from + window)).log10();
            let peak = |out: &[f32], from: i64, to: i64| {
                frames(out, from, to)
                    .iter()
                    .fold(0.0f32, |m, s| m.max(s.abs()))
            };
            // Retimed parts cross over within 2.5 ms on either side of the cut.
            let fade = RATE as i64 / 400;
            for (out, how) in [
                (mix(&project, seconds), "exported"),
                (play(&project, 0.0, seconds), "played"),
            ] {
                let left = level(&out, at - 4 * window);
                let right = level(&out, end - 3 * window);
                let off = |from: i64, steady: f64| (level(&out, from) - steady).abs();
                assert!(
                    off(at - fade - window, left) < 1.0,
                    "{what}, {how}: the left part ends at {:.1} dBFS instead of {left:.1}",
                    level(&out, at - fade - window)
                );
                for k in 0..10 {
                    let from = at + fade + k * window;
                    assert!(
                        off(from, right) < 1.0,
                        "{what}, {how}: the right part plays at {:.1} dBFS {} ms after the \
                         cut instead of {right:.1}",
                        level(&out, from),
                        k * 20
                    );
                }
                let loudest = peak(&out, at - 5 * window, at - 4 * window).max(peak(
                    &out,
                    end - 3 * window,
                    end - 2 * window,
                ));
                let around = peak(&out, at - window, at + 10 * window);
                assert!(
                    around < 1.12 * loudest,
                    "{what}, {how}: peaks at {around} around the cut ({loudest} elsewhere)"
                );
            }
        }
    }
}

#[test]
fn stills_are_silent() {
    let mut project = one_clip(tone(440, 30), (0.0, 1.0, 1.0, 1.0), |_| {});
    // Stills never have an audio stream once loaded; the mixer does not rely on it.
    project.timeline.tracks[0].clips[0].speed = Speed::STILL;
    let out = mix(&project, 1.0);
    assert!(out.iter().all(|s| *s == 0.0));
}

#[test]
fn leveling_applies_the_gain_of_the_source_measurement() {
    let leveled = one_clip(tone(440, 30), (0.0, 1.0, 4.0, 2.0), |c| {
        c.audio.effects.leveling = Some(Leveling { target_lufs: -16.0 })
    });
    let plain = one_clip(tone(440, 30), (0.0, 1.0, 4.0, 2.0), |_| {});
    let clip = &leveled.timeline.tracks[0].clips[0];
    // What is measured is the media the clip plays, whatever its speed.
    let key = AnalysisKey::of(&leveled, clip).unwrap();
    assert_eq!(key.range, (clip.source_in, clip.source_out()));
    let lufs = analyze(&key).unwrap().integrated_lufs.unwrap();
    let gain = db_to_gain((-16.0 - lufs) as f32);
    let mut mixer = OfflineMixer::new(Arc::new(leveled), RATE).with_analysis(AudioAnalysis::new());
    let a = render(&mut mixer, 0.0, 2.0, 480);
    let b = mix(&plain, 2.0);
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        assert!(
            (x - y * gain).abs() < 1e-5,
            "sample {i}: {x} vs {}",
            y * gain
        );
    }
    assert!(rms(&a) > 0.1);
}

/// A quiet 300 Hz tone (about −37 dBFS), 40 s: leveling raises it by some 20 dB.
fn quiet_voice() -> PathBuf {
    wav("quiet-300-40.wav", 40 * RATE as usize, |i| {
        0.02 * sine(300.0, i)
    })
}

/// A leveled clip of [`quiet_voice`] from 1.23 s of the file, 307 frames at 30 fps
/// long (few speeds divide that into whole frames).
fn leveled_voice() -> (Project, ct_model::ClipId) {
    let project = one_clip(quiet_voice(), (0.0, 1.23, 10.0, 1.0), |c| {
        c.duration = FrameRate::FPS_30.time_of_frame(307);
        c.audio.effects.leveling = Some(Leveling { target_lufs: -16.0 })
    });
    let id = project.timeline.tracks[0].clips[0].id;
    (project, id)
}

/// The level (dB) of `project` played from `at` (seconds) on for 50 ms (before a
/// measurement asked for meanwhile can arrive), right after playback starts with the
/// measurements in `analysis`, relative to the same clips without leveling.
fn level_when_played(project: &Project, analysis: &AudioAnalysis, at: f64) -> f64 {
    let mut mixer =
        OfflineMixer::for_playback(Arc::new(project.clone()), RATE).with_analysis(analysis.clone());
    let leveled = render(&mut mixer, at, 0.05, CHUNK_FRAMES);
    let mut plain = project.clone();
    for clip in &mut plain.timeline.tracks[0].clips {
        clip.audio.effects.leveling = None;
    }
    let mut mixer = OfflineMixer::new(Arc::new(plain), RATE);
    let unleveled = render(&mut mixer, at, 0.05, CHUNK_FRAMES);
    20.0 * (rms(&leveled) / rms(&unleveled)).log10()
}

#[test]
fn speed_changes_keep_the_leveling_measurement() {
    // A new speed snaps the clip's length to the frame grid, and Fit to and dragging an
    // edge round the speed down: the end of the media range the clip plays moves by up
    // to a frame's worth. It is still the range measured before, so playback goes on
    // leveled right away instead of waiting for a new measurement.
    use ct_model::timeline::Edge;
    let (project, id) = leveled_voice();
    let key = |p: &Project| AnalysisKey::of(p, p.timeline.clip(id).unwrap()).unwrap();
    let analysis = AudioAnalysis::new();
    let measured = analysis.get_blocking(&key(&project));
    let gain = measured.gain_db(&project.timeline.tracks[0].clips[0].audio.effects) as f64;
    assert!(gain > 15.0, "leveling raises the quiet voice by {gain} dB");
    let mut edits: Vec<(String, Project)> = Vec::new();
    for factor in [1.25, 1.5, 2.0, 0.75, 4.0, 8.0, 0.3] {
        let mut p = project.clone();
        let speed = Speed::from_factor(factor);
        p.timeline
            .set_speed(&[id], speed, Some(FrameRate::FPS_30))
            .unwrap();
        edits.push((format!("{factor}×"), p));
    }
    for (edge, t) in [(Edge::End, 7.77), (Edge::Start, 4.0)] {
        let mut p = project.clone();
        p.timeline
            .retime_edge(&[id], edge, Time::from_seconds(t))
            .unwrap();
        edits.push((format!("{edge:?} edge to {t} s"), p));
    }
    let moved = edits
        .iter()
        .filter(|(_, p)| key(p).range != key(&project).range)
        .count();
    assert!(moved >= 5, "the range moves in {moved} cases");
    for (what, p) in &edits {
        assert_eq!(analysis.get(&key(p)), Some(measured), "{what}");
        let start = p.timeline.clip(id).unwrap().start.as_seconds();
        let level = level_when_played(p, &analysis, start + 0.5);
        assert!(
            (level - gain).abs() < 0.5,
            "{what}: played {level:.1} dB louder instead of {gain:.1}"
        );
    }
}

#[test]
fn a_new_range_plays_at_the_old_gain_until_measured() {
    // Trimming or splitting the clip measures its new range. Meanwhile playback keeps
    // the gain of the range measured before instead of playing unleveled.
    let (project, id) = leveled_voice();
    let key = |p: &Project, id| AnalysisKey::of(p, p.timeline.clip(id).unwrap()).unwrap();
    let analysis = AudioAnalysis::new();
    let measured = analysis.get_blocking(&key(&project, id));
    let gain = measured.gain_db(&project.timeline.tracks[0].clips[0].audio.effects) as f64;
    let mut trimmed = project.clone();
    trimmed
        .timeline
        .trim_end(id, Time::from_seconds(12.0))
        .unwrap();
    let mut split = project.clone();
    let right = split
        .timeline
        .split(&[id], Time::from_seconds(8.0))
        .unwrap()[0];
    for (what, p, id, at) in [
        ("trimmed", &trimmed, id, 1.0),
        ("split, the first part", &split, id, 1.0),
        ("split, the second part", &split, right, 9.0),
    ] {
        assert_eq!(analysis.get(&key(p, id)), None, "{what}: a new range");
        let level = level_when_played(p, &analysis, at);
        assert!(
            (level - gain).abs() < 1.0,
            "{what}: played {level:.1} dB louder instead of {gain:.1}"
        );
    }
}

// ------------------------------------------------------------- benches and measurements

/// CPU time the calling thread has used so far. Unlike wall time, it hardly grows when
/// other work keeps the machine busy (it advances in steps of the system timer, about
/// 16 ms).
#[cfg(windows)]
fn thread_cpu_time() -> Duration {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn GetThreadTimes(
            thread: *mut c_void,
            creation: *mut u64,
            exit: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
    }
    let (mut creation, mut exit, mut kernel, mut user) = (0u64, 0u64, 0u64, 0u64);
    // SAFETY: the pseudo handle of the current thread is always valid, and each pointer
    // refers to a live u64, which has the size of a FILETIME and at least its alignment.
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    assert_ne!(ok, 0, "GetThreadTimes failed");
    // FILETIME counts 100 ns.
    Duration::from_nanos((kernel + user) * 100)
}

/// Elsewhere wall time stands in for it, which a busy machine inflates.
#[cfg(not(windows))]
fn thread_cpu_time() -> Duration {
    use std::sync::OnceLock;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

/// Seconds of CPU per second of output for `project` rendered from 0 for `seconds`.
fn cost(project: &Project, seconds: f64) -> f64 {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), RATE);
    mixer.prepare((Time::ZERO, Time::from_seconds(seconds)));
    let started = thread_cpu_time();
    render(&mut mixer, 0.0, seconds, 4_096);
    (thread_cpu_time() - started).as_secs_f64() / seconds
}

#[test]
#[ignore = "bench: run in release"]
fn bench_a_two_times_voice() {
    let plain = one_clip(tone(440, 60), (0.0, 0.0, 60.0, 1.0), |_| {});
    let fast = one_clip(tone(440, 60), (0.0, 0.0, 60.0, 2.0), |_| {});
    let (base, retimed) = (cost(&plain, 30.0), cost(&fast, 30.0));
    eprintln!(
        "1× voice: {:.2} % of a core; 2× keep pitch: {:.2} %",
        base * 100.0,
        retimed * 100.0
    );
    assert!(retimed < 0.03, "{:.2} % of a core", retimed * 100.0);
}

/// Pink noise and a tone, 110 s: material for the noise removal at ten times.
fn long_noisy_voice() -> PathBuf {
    ffmpeg_fixture(
        "noisy-voice-110.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "anoisesrc=color=pink:amplitude=0.05:sample_rate=48000:duration=110:seed=7",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=180:sample_rate=48000:duration=110",
            "-filter_complex",
            "amix=inputs=2:normalize=0",
        ],
    )
}

#[test]
#[ignore = "bench: run in release"]
fn bench_ten_times_with_effects() {
    let project = one_clip(long_noisy_voice(), (0.0, 0.0, 100.0, 10.0), |c| {
        let fx = &mut c.audio.effects;
        fx.noise_removal = Some(NoiseRemoval { amount: 0.8 });
        fx.leveling = Some(Leveling { target_lufs: -16.0 });
        fx.compressor = Some(Compressor::default());
    });
    let per_second = cost(&project, 10.0);
    eprintln!(
        "10× with noise removal, leveling and compressor: {:.1}× real time",
        1.0 / per_second
    );
    assert!(
        1.0 / per_second >= 3.0,
        "{:.1}× real time",
        1.0 / per_second
    );
}

/// A 220 Hz tone with eight harmonics (amplitudes 1/h), 30 s.
fn harmonic_tone() -> PathBuf {
    wav("harmonic-220.wav", 30 * RATE as usize, |i| {
        (1..=8)
            .map(|h| 0.25 * sine(220.0 * h as f64, i) / h as f64)
            .sum()
    })
}

/// Clicks every 100 ms from 0.05 s on: 1 ms of 4 kHz under a Hann window, 21 s.
fn clicks() -> PathBuf {
    let length = RATE as usize / 1_000;
    wav("clicks.wav", 21 * RATE as usize, |i| {
        let at = (i + RATE as usize / 20) % (RATE as usize / 10);
        if at < length && i >= RATE as usize / 20 {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * at as f64 / length as f64).cos();
            0.8 * w * sine(4_000.0, i)
        } else {
            0.0
        }
    })
}

/// How clicks come out at `speed` (pitch kept): copies per click (runs above a tenth of
/// the loudest, more than 2 ms apart) and the time from the first to the last (ms).
fn click_smear(speed: f64) -> (f64, f64) {
    let project = one_clip(clicks(), (0.0, 0.0, 20.0, speed), |_| {});
    let out = mix(&project, 20.0 / speed);
    let spacing = 0.1 / speed;
    let (mut copies, mut spread, mut count) = (0.0, 0.0, 0.0);
    for k in 2..190 {
        let centre = (0.05 + 0.1 * k as f64) / speed;
        let from = ((centre - spacing / 2.0) * RATE as f64) as usize;
        let to = (((centre + spacing / 2.0) * RATE as f64) as usize).min(out.len() / 2);
        let window: Vec<f32> = (from..to).map(|i| out[i * 2].abs()).collect();
        let peak = window.iter().fold(0.0f32, |m, s| m.max(*s));
        let loud: Vec<usize> = (0..window.len())
            .filter(|i| window[*i] > 0.1 * peak)
            .collect();
        if loud.is_empty() {
            continue;
        }
        let gap = RATE as usize / 500;
        copies += 1.0 + loud.windows(2).filter(|w| w[1] - w[0] > gap).count() as f64;
        spread += (loud[loud.len() - 1] - loud[0]) as f64 / RATE as f64 * 1_000.0;
        count += 1.0;
    }
    (copies / count, spread / count)
}

#[test]
#[ignore = "measurement report: run in release with --nocapture"]
fn measurement_report() {
    let speeds = [0.1, 0.25, 0.5, 0.75, 1.5, 2.0, 4.0, 10.0];
    eprintln!("\n== Pitch (Hz) of a 440 Hz sine and of a 220 Hz harmonic tone's fundamental");
    eprintln!("speed   keep: sine    harm   tape: sine (expected)  harm (expected)");
    for speed in speeds {
        let pitch = |path: PathBuf, keep_pitch: bool| {
            let project = one_clip(path, (0.0, 1.0, 2.0 * speed, speed), |c| {
                c.audio.keep_pitch = keep_pitch
            });
            let clip = &project.timeline.tracks[0].clips[0];
            let out = mix(&project, 2.0);
            let (first, end) = sample_range(clip);
            dominant_frequency(frames(&out, first + 4_800, end - 4_800))
        };
        eprintln!(
            "{speed:>5}×  {:>10.2} {:>7.2}  {:>10.2} ({:>7.1}) {:>7.2} ({:>6.1})",
            pitch(tone(440, 30), true),
            pitch(harmonic_tone(), true),
            pitch(tone(440, 30), false),
            440.0 * speed,
            pitch(harmonic_tone(), false),
            220.0 * speed,
        );
    }
    eprintln!("\n== Pitch shift at 1× (Hz, expected in parentheses)");
    for semitones in [-12.0f32, -7.0, 7.0, 12.0] {
        let pitch = |path: PathBuf| {
            let project = one_clip(path, (0.0, 1.0, 2.0, 1.0), |c| c.audio.pitch = semitones);
            let out = mix(&project, 2.0);
            dominant_frequency(frames(&out, 4_800, 91_200))
        };
        let factor = 2f64.powf(semitones as f64 / 12.0);
        eprintln!(
            "{semitones:+} st: sine {:.2} ({:.2}), harmonic {:.2} ({:.2})",
            pitch(tone(440, 30)),
            440.0 * factor,
            pitch(harmonic_tone()),
            220.0 * factor
        );
    }
    eprintln!("\n== Duration: where the sound is, and the level of its first and last 5 ms");
    for speed in speeds {
        for keep_pitch in [true, false] {
            let project = one_clip(tone(440, 30), (0.5, 1.0, 2.0 * speed, speed), |c| {
                c.audio.keep_pitch = keep_pitch
            });
            let clip = &project.timeline.tracks[0].clips[0];
            let out = mix(&project, 3.0);
            let (first, end) = sample_range(clip);
            let edge = (RATE / 200) as i64;
            let middle = rms(frames(&out, first + edge, end - edge));
            let db = |x: f64| 20.0 * (x / middle).log10();
            let audible: Vec<i64> = (0..(out.len() / 2) as i64)
                .filter(|i| out[*i as usize * 2] != 0.0)
                .collect();
            eprintln!(
                "{speed:>5}× {}: sound in {}..{}, clip {first}..{end}; head {:+.2} dB, tail {:+.2} dB",
                if keep_pitch { "keep" } else { "tape" },
                audible[0],
                audible[audible.len() - 1] + 1,
                db(rms(frames(&out, first, first + edge))),
                db(rms(frames(&out, end - edge, end))),
            );
        }
    }
    eprintln!("\n== Sync of 50 ms bursts over 20 s of media (ms of the timeline)");
    eprintln!("speed  mode  heard  mean onset    min    max  mean end  mean centre   drift");
    for speed in speeds {
        for keep_pitch in [true, false] {
            let heard = heard_bursts(speed, keep_pitch);
            let ms = |v: f64| v * 1_000.0;
            let onsets = || heard.iter().map(|b| b.onset);
            eprintln!(
                "{speed:>5}× {}  {:>2}/40  {:>+10.2} {:>+6.1} {:>+6.1}  {:>+8.2}  {:>+11.2} {:>+7.2}",
                if keep_pitch { "keep" } else { "tape" },
                heard.len(),
                ms(mean(onsets())),
                ms(onsets().fold(f64::MAX, f64::min)),
                ms(onsets().fold(f64::MIN, f64::max)),
                ms(mean(heard.iter().map(|b| b.end))),
                ms(mean(heard.iter().map(|b| (b.onset + b.end) / 2.0))),
                ms(drift(&heard)),
            );
        }
    }
    eprintln!("\n== Clicks (1 ms) with the pitch kept: copies per click and their spread");
    for speed in speeds {
        let (copies, spread) = click_smear(speed);
        eprintln!("{speed:>5}×: {copies:.2} copies over {spread:.1} ms");
    }
    eprintln!("\n== CPU per second of output (this build)");
    let plain = one_clip(tone(440, 60), (0.0, 0.0, 60.0, 1.0), |_| {});
    eprintln!("1× plain: {:.2} % of a core", cost(&plain, 20.0) * 100.0);
    for (speed, keep_pitch) in [
        (2.0, true),
        (0.5, true),
        (2.0, false),
        (10.0, true),
        (10.0, false),
    ] {
        let span = (60.0f64).min(20.0 * speed);
        let project = one_clip(tone(440, 60), (0.0, 0.0, span, speed), |c| {
            c.audio.keep_pitch = keep_pitch
        });
        eprintln!(
            "{speed}× {}: {:.2} % of a core",
            if keep_pitch { "keep" } else { "tape" },
            cost(&project, span / speed) * 100.0
        );
    }
}
