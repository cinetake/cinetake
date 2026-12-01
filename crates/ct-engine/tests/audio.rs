//! Mixer features: fades, volume envelope, track volume, clip effects, ducking, and
//! output that does not depend on the chunk size.

use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use ct_audio::ManualDevice;
use ct_audio::dsp::{LoudnessMeter, fade_gain};
use ct_engine::TimelinePlayer;
use ct_engine::audio_analysis::{AnalysisKey, AudioAnalysis};
use ct_engine::export::{ExportJob, ExportKind, export};
use ct_engine::mixer::{AudioChange, OfflineMixer, audio_change};
use ct_media::AudioSettings;
use ct_model::audio::{
    Compressor, Ducking, Leveling, Limiter, NoiseRemoval, Normalize, db_to_gain, gain_to_db,
};
use ct_model::{Clip, ClipSource, Easing, FrameRate, MediaId, MediaItem, Project, Time};

const RATE: u32 = 48_000;

fn fixture(name: &str, args: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("audio-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(name);
    if !out.exists() {
        // Tests run in parallel: write to a private file and move it into place, so no
        // test ever opens a half-written fixture.
        let tmp = dir
            .join(format!("tmp-{:?}-{name}", std::thread::current().id()).replace(['(', ')'], ""));
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success());
        if std::fs::rename(&tmp, &out).is_err() {
            // Another test was faster (and may have the file open).
            let _ = std::fs::remove_file(&tmp);
        }
    }
    out
}

/// A sine tone at amplitude 1/8 (FFmpeg's default), `seconds` long.
fn tone(frequency: u32, seconds: u32) -> PathBuf {
    fixture(
        &format!("tone-{frequency}-{seconds}.wav"),
        &[
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency={frequency}:sample_rate=48000:duration={seconds}"),
        ],
    )
}

/// Pink noise with a tone: something for the noise removal to work on.
fn noisy_voice() -> PathBuf {
    fixture(
        "noisy-voice.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "anoisesrc=color=pink:amplitude=0.05:sample_rate=48000:duration=3:seed=7",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=180:sample_rate=48000:duration=3",
            "-filter_complex",
            "amix=inputs=2:normalize=0",
        ],
    )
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

fn audio_clip(item: &MediaItem, start: f64, duration: f64) -> Clip {
    Clip::new(
        Time::from_seconds(start),
        Time::from_seconds(duration),
        ClipSource::Media {
            media: item.id,
            video_stream: None,
            audio_stream: Some(item.info.audio[0].index),
        },
        Time::ZERO,
        Some(item.info.duration),
    )
}

/// A project with one tone clip on track 0, changed by `edit`.
fn one_clip(start: f64, duration: f64, edit: impl FnOnce(&mut Clip)) -> Project {
    let mut project = Project::default();
    let item = add_media(&mut project, 1, tone(500, 4));
    let mut clip = audio_clip(&item, start, duration);
    edit(&mut clip);
    project.timeline.insert_clip(0, clip).unwrap();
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

fn mix(project: &Project, seconds: f64, chunk: usize) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), RATE);
    render(&mut mixer, 0.0, seconds, chunk)
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

/// RMS of the left channel between two times.
fn rms_at(samples: &[f32], from: f64, to: f64) -> f32 {
    let (a, b) = ((from * RATE as f64) as usize, (to * RATE as f64) as usize);
    rms(&samples[a * 2..b * 2])
}

fn max_difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

#[test]
fn fades_apply_sample_accurately() {
    let plain = mix(&one_clip(0.5, 2.0, |_| {}), 3.0, 480);
    let faded_project = one_clip(0.5, 2.0, |c| {
        c.audio.fade_in = Time::from_seconds(0.5);
        c.audio.fade_out = Time::from_seconds(0.25);
    });
    let faded = mix(&faded_project, 3.0, 480);
    let clip = &faded_project.timeline.tracks[0].clips[0];
    for i in 0..faded.len() / 2 {
        let t = Time::from_samples(i as i64, RATE) - clip.start;
        let gain = if t < Time::ZERO || t >= clip.duration {
            0.0
        } else {
            fade_gain(&clip.audio, clip.duration, t)
        };
        let expected = plain[i * 2] * gain;
        assert!(
            (faded[i * 2] - expected).abs() < 1e-6,
            "frame {i}: {} instead of {expected}",
            faded[i * 2]
        );
    }
    // Half way through the fade in the level is sin(45°) of the full level.
    let full = rms_at(&plain, 1.0, 2.0);
    let quarter = rms_at(&faded, 0.74, 0.76);
    assert!((quarter / full - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.03);
    assert!(
        rms_at(&faded, 2.495, 2.5) < full * 0.05,
        "silent at the end"
    );
}

#[test]
fn volume_envelope_and_track_volume() {
    let plain = mix(&one_clip(0.0, 3.0, |_| {}), 3.0, 480);
    let mut project = one_clip(0.0, 3.0, |c| {
        let volume = &mut c.audio.volume;
        volume.set_at(Time::from_seconds(1.0), 1.0, true);
        volume.set_at(Time::from_seconds(2.0), 0.25, true);
        volume.keyframes[0].easing = Easing::Linear;
    });
    project.timeline.tracks[0].volume = 0.5;
    let shaped = mix(&project, 3.0, 480);
    let clip = project.timeline.tracks[0].clips[0].clone();
    for i in (0..shaped.len() / 2).step_by(7) {
        let t = Time::from_samples(i as i64, RATE);
        let expected = plain[i * 2] * clip.audio.volume.at(t) * 0.5;
        assert!((shaped[i * 2] - expected).abs() < 1e-6, "frame {i}");
    }
    // 1.5 s: half way down the ramp from 1 to 0.25, at half track volume.
    let i = 72_000;
    assert!((shaped[i * 2] - plain[i * 2] * 0.625 * 0.5).abs() < 1e-6);
}

#[test]
fn ducking_lowers_music_only_while_speech_plays() {
    let mut project = Project::default();
    let music = add_media(&mut project, 1, tone(220, 4));
    let speech = add_media(&mut project, 2, tone(1000, 4));
    project
        .timeline
        .insert_clip(0, audio_clip(&music, 0.0, 4.0))
        .unwrap();
    project.timeline.add_track(1);
    project
        .timeline
        .insert_clip(1, audio_clip(&speech, 1.0, 1.0))
        .unwrap();
    project.timeline.tracks[0].ducking = Some(Ducking {
        depth_db: 12.0,
        threshold_db: -40.0,
        attack_ms: 50.0,
        release_ms: 200.0,
    });
    let full = mix(&project, 4.0, 480);
    // The music alone is what the full mix has beyond the speech alone.
    let mut speech_only = project.clone();
    speech_only.timeline.tracks[0].muted = true;
    let speech = mix(&speech_only, 4.0, 480);
    let music: Vec<f32> = full.iter().zip(&speech).map(|(a, b)| a - b).collect();

    let before = rms_at(&music, 0.2, 0.9);
    let during = rms_at(&music, 1.5, 1.95);
    let after = rms_at(&music, 3.3, 3.9);
    let reduction = gain_to_db(during / before);
    assert!(
        (reduction + 12.0).abs() < 0.5,
        "lowered by {reduction} dB while speech plays"
    );
    assert!(
        gain_to_db(after / before).abs() < 0.3,
        "back to full level afterwards"
    );
    assert!(
        (before - 0.125 / 2f32.sqrt()).abs() < 0.005,
        "untouched before"
    );
    // The speech itself is not lowered.
    assert!((rms_at(&speech, 1.2, 1.9) - 0.125 / 2f32.sqrt()).abs() < 0.005);
}

/// Every effect on one clip, plus envelope, fades and a ducked track.
fn busy_project() -> Project {
    let mut project = Project::default();
    let voice = add_media(&mut project, 1, noisy_voice());
    let music = add_media(&mut project, 2, tone(220, 4));
    project
        .timeline
        .insert_clip(0, audio_clip(&music, 0.0, 3.0))
        .unwrap();
    project.timeline.tracks[0].ducking = Some(Ducking::default());
    project.timeline.add_track(1);
    let mut clip = audio_clip(&voice, 0.3, 2.5);
    clip.source_in = Time::from_seconds(0.2);
    clip.audio.fade_in = Time::from_seconds(0.3);
    clip.audio.fade_out = Time::from_seconds(0.4);
    clip.audio.volume.set_at(Time::from_seconds(1.0), 1.5, true);
    clip.audio.volume.set_at(Time::from_seconds(2.0), 0.8, true);
    let fx = &mut clip.audio.effects;
    fx.noise_removal = Some(NoiseRemoval { amount: 0.9 });
    fx.leveling = Some(Leveling { target_lufs: -14.0 });
    fx.compressor = Some(Compressor::default());
    fx.limiter = Some(Limiter::default());
    project.timeline.insert_clip(1, clip).unwrap();
    project
}

#[test]
fn output_does_not_depend_on_the_chunk_size() {
    let project = busy_project();
    for rate in [48_000, 44_100] {
        let render_with = |chunk| {
            let mut mixer = OfflineMixer::new(Arc::new(project.clone()), rate);
            render(&mut mixer, 0.0, 3.2, chunk)
        };
        // Playback renders 480 frames at a time, exports 4096 or one video frame.
        let live = render_with(480);
        assert!(rms(&live) > 0.01, "audible at {rate} Hz");
        for chunk in [4096, 1600, 333, 1] {
            let other = render_with(chunk);
            assert_eq!(
                max_difference(&live, &other),
                0.0,
                "chunks of {chunk} at {rate} Hz"
            );
        }
    }
}

#[test]
fn seeking_resets_the_effect_state() {
    let project = Arc::new(busy_project());
    let mut fresh = OfflineMixer::new(project.clone(), RATE);
    let expected = render(&mut fresh, 1.7, 0.8, 480);
    // Play from the start, then jump: the result is that of a fresh start there.
    let mut mixer = OfflineMixer::new(project, RATE);
    render(&mut mixer, 0.0, 1.0, 480);
    mixer.reset();
    let after_seek = render(&mut mixer, 1.7, 0.8, 480);
    assert_eq!(max_difference(&after_seek, &expected), 0.0);
}

#[test]
fn changed_settings_keep_clips_playing() {
    let project = |volume: f32, threshold_db: f32| {
        Arc::new(one_clip(0.0, 3.0, |c| {
            c.audio.volume.value = volume;
            c.audio.effects.noise_removal = Some(NoiseRemoval { amount: 0.5 });
            c.audio.effects.compressor = Some(Compressor {
                threshold_db,
                ..Default::default()
            });
        }))
    };
    let mut continuous = OfflineMixer::new(project(1.0, -20.0), RATE);
    let expected = render(&mut continuous, 0.0, 2.0, 480);

    // Lowering the volume while playing keeps the effects' states: the rest is the
    // continuous mix at half the level (the volume comes after the effects).
    let mut mixer = OfflineMixer::new(project(1.0, -20.0), RATE);
    let first = render(&mut mixer, 0.0, 1.0, 480);
    let quieter = project(0.5, -20.0);
    assert_eq!(
        audio_change(mixer.project(), &quieter),
        AudioChange::Settings
    );
    mixer.update_project(quieter);
    let second = render(&mut mixer, 1.0, 1.0, 480);
    assert_eq!(first[..], expected[..first.len()]);
    // The master limiter had already mixed the frames it looks ahead at.
    let lookahead = ct_audio::dsp::master_limiter(RATE).latency();
    for (i, (a, b)) in second.iter().zip(&expected[first.len()..]).enumerate() {
        let gain = if i < lookahead * 2 { 1.0 } else { 0.5 };
        assert_eq!(*a, b * gain);
    }

    // A new threshold applies from the change on: once the compressor has followed
    // it (attack 10 ms), the level is that of a mix with this threshold throughout.
    let harder = project(0.5, -40.0);
    mixer.update_project(harder.clone());
    let third = render(&mut mixer, 2.0, 0.5, 480);
    let mut fresh = OfflineMixer::new(harder, RATE);
    let reference = render(&mut fresh, 0.0, 2.5, 480);
    let settled = 2 * RATE as usize / 4;
    let (now, then) = (
        rms(&third[settled..]),
        rms(&reference[reference.len() - third.len() + settled..]),
    );
    assert!((now / then - 1.0).abs() < 0.03, "{now} vs {then}");
    assert!(rms(&third[..2 * 480]) > 0.001, "no gap");

    // Moving the clip starts over.
    let mut moved = (*project(0.5, -40.0)).clone();
    moved.timeline.tracks[0].clips[0].start = Time::from_seconds(0.5);
    assert_eq!(audio_change(mixer.project(), &moved), AudioChange::Layout);
}

#[test]
fn noise_removal_lowers_the_noise() {
    let mut project = Project::default();
    let voice = add_media(&mut project, 1, noisy_voice());
    project
        .timeline
        .insert_clip(0, audio_clip(&voice, 0.0, 3.0))
        .unwrap();
    let plain = mix(&project, 3.0, 480);
    project.timeline.tracks[0].clips[0]
        .audio
        .effects
        .noise_removal = Some(NoiseRemoval { amount: 1.0 });
    let cleaned = mix(&project, 3.0, 480);
    // Compare the level away from the 180 Hz tone: the difference of neighbouring
    // samples is dominated by the (pink) noise's high frequencies.
    let high = |s: &[f32]| {
        let left: Vec<f32> = s.iter().step_by(2).copied().collect();
        let diff: Vec<f32> = left[48_000..].windows(2).map(|w| w[1] - w[0]).collect();
        rms(&diff)
    };
    assert!(
        high(&cleaned) < high(&plain) * 0.5,
        "high band {} vs {}",
        high(&cleaned),
        high(&plain)
    );
}

#[test]
fn noise_removal_at_another_rate_stays_in_sync() {
    // Noise removal runs at 48 kHz and is resampled to the 44.1 kHz mix. With a tiny
    // amount it is nearly transparent: the result must line up with the plain mix
    // (one sample off would differ by 0.125 · 2π · 500 / 44 100 ≈ 0.009).
    let mixed = |amount: Option<f32>| {
        let project = one_clip(0.5, 2.0, |c| {
            c.audio.effects.noise_removal = amount.map(|amount| NoiseRemoval { amount });
        });
        let mut mixer = OfflineMixer::new(Arc::new(project), 44_100);
        render(&mut mixer, 0.0, 3.0, 480)
    };
    let plain = mixed(None);
    let denoised = mixed(Some(0.001));
    let middle = 44_100 * 2..44_100 * 2 * 2;
    let difference = max_difference(&plain[middle.clone()], &denoised[middle]);
    assert!(difference < 1e-3, "max difference {difference}");
    assert!(rms(&denoised[..44_100]) < 1e-6, "silent before the clip");
}

#[test]
fn leveling_waits_for_the_measurement_while_playing() {
    // A long clip: measuring it takes far longer than mixing the first chunk.
    let long_clip = |leveling: Option<Leveling>| {
        let mut project = Project::default();
        let item = add_media(&mut project, 1, tone(500, 40));
        let mut clip = audio_clip(&item, 0.0, 40.0);
        clip.audio.effects.leveling = leveling;
        project.timeline.insert_clip(0, clip).unwrap();
        project
    };
    let project = long_clip(Some(Leveling { target_lufs: -10.0 }));
    let clip = project.timeline.tracks[0].clips[0].clone();
    let key = AnalysisKey::of(&project, &clip).unwrap();
    let plain = mix(&long_clip(None), 3.0, 480);

    // Export: leveled from the first sample.
    let analysis = AudioAnalysis::new();
    let mut export = OfflineMixer::new(Arc::new(project.clone()), RATE).with_analysis(analysis);
    let leveled = render(&mut export, 0.0, 3.0, 480);
    let loudness = ct_engine::audio_analysis::analyze(&key).unwrap();
    let lufs = loudness.integrated_lufs.unwrap();
    let gain = db_to_gain((-10.0 - lufs) as f32);
    assert!((leveled[2_000] - plain[2_000] * gain).abs() < 1e-5);
    assert!(gain > 1.5, "the tone is boosted ({lufs} LUFS)");

    // Playback: unchanged until the background measurement is done, then gliding.
    let analysis = AudioAnalysis::new();
    let mut live =
        OfflineMixer::for_playback(Arc::new(project), RATE).with_analysis(analysis.clone());
    let first = render(&mut live, 0.0, 0.01, 480);
    assert_eq!(max_difference(&first, &plain[..first.len()]), 0.0);
    let started = Instant::now();
    while analysis.get(&key).is_none() {
        assert!(started.elapsed() < Duration::from_secs(10), "measured");
        std::thread::sleep(Duration::from_millis(5));
    }
    let later = render(&mut live, 0.01, 1.0, 480);
    // Leveled once the glide is over: the whole of 0.5 s to 0.6 s (single samples of
    // the tone may sit at a zero crossing, where any gain gives 0).
    let (from, to, offset) = (24_000, 28_800, 480);
    let expected: Vec<f32> = plain[from * 2..to * 2].iter().map(|s| s * gain).collect();
    let played = &later[(from - offset) * 2..(to - offset) * 2];
    assert!(rms(&expected) > 0.2, "{}", rms(&expected));
    assert!(
        max_difference(played, &expected) < 1e-5,
        "RMS {} played, {} leveled",
        rms(played),
        rms(&expected)
    );
}

#[test]
fn export_with_normalize_and_limiter() {
    let mut project = Project::default();
    let item = add_media(&mut project, 1, tone(500, 4));
    let mut quiet = audio_clip(&item, 0.0, 1.0);
    quiet.audio.effects.normalize = Some(Normalize { peak_db: -6.0 });
    project.timeline.insert_clip(0, quiet).unwrap();
    // The limiter comes after the compressor's makeup gain (and before the volume).
    let mut loud = audio_clip(&item, 1.0, 1.0);
    loud.audio.effects.compressor = Some(Compressor {
        ratio: 1.0,
        makeup_db: 20.0,
        ..Default::default()
    });
    loud.audio.effects.limiter = Some(Limiter {
        ceiling_db: -3.0,
        release_ms: 80.0,
    });
    project.timeline.insert_clip(0, loud).unwrap();

    let path = |name: &str| {
        let p = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("export-out")
            .join(name);
        let _ = std::fs::remove_file(&p);
        p
    };
    let job = |path: PathBuf| ExportJob {
        path,
        range: (Time::ZERO, Time::from_seconds(2.0)),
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
    let (a, b) = (path("normalized-a.wav"), path("normalized-b.wav"));
    export(
        &project,
        &job(a.clone()),
        None,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    export(
        &project,
        &job(b.clone()),
        None,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(
        std::fs::read(&a).unwrap(),
        std::fs::read(&b).unwrap(),
        "exports are deterministic"
    );

    let mut decoder = ct_media::AudioDecoder::open(&a, None, RATE, 2).unwrap();
    let mut samples = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        samples.extend(chunk.samples);
    }
    let peak = |from: usize, to: usize| {
        samples[from * 2..to * 2]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()))
    };
    let normalized = peak(1_000, 47_000);
    assert!(
        (normalized - db_to_gain(-6.0)).abs() < 0.005,
        "normalized peak {normalized}"
    );
    let limited = peak(49_000, 95_000);
    assert!(
        limited <= db_to_gain(-3.0) + 1e-4 && limited > db_to_gain(-3.0) * 0.97,
        "limited peak {limited}"
    );
}

// ------------------------------------------------------------ playback (mixer thread)

/// Frames the playback mixer renders at a time.
const CHUNK: usize = ct_engine::mixer::CHUNK_FRAMES;

fn wait_until(what: &str, mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > Duration::from_secs(10) {
            eprintln!("timed out waiting: {what}");
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

/// Whether the device's buffer is as full as the mixer fills it.
fn buffer_full(device: &ManualDevice) -> bool {
    device.ready_frames() + CHUNK > device.capacity_frames()
}

/// Lets the paused device run (it drops cleared audio and plays nothing) until the
/// mixer has filled the buffer again after clearing it; `false` when it never
/// cleared. The player's first fill involves no clear (it starts without a seek).
fn refilled_after_clear(device: &mut ManualDevice, what: &str) -> bool {
    let mut silence = [1.0f32; CHUNK * 2];
    wait_until(what, || {
        device.pull(&mut silence);
        assert!(silence.iter().all(|s| *s == 0.0), "paused");
        device.cleared_at() > 0 && buffer_full(device)
    })
}

/// Plays `seconds` like a sound card: one callback of `CHUNK` frames whenever the
/// mixer has that much ready (a device would play silence in between, which a
/// comparison could not tell apart from a wrong level).
fn play_out(device: &mut ManualDevice, seconds: f64) -> Vec<f32> {
    let frames = (seconds * RATE as f64).round() as usize;
    let mut out = vec![0.0f32; frames * 2];
    for callback in out.chunks_mut(CHUNK * 2) {
        let wanted = callback.len() / 2;
        assert!(wait_until("the mixer keeps up", || device.ready_frames() >= wanted));
        device.pull(callback);
    }
    out
}

/// A paused player for `project` on a manual device, with its buffer filled.
fn paused_player(project: &Project) -> (TimelinePlayer, ManualDevice) {
    let (output, sink, device) = ct_audio::manual_output(RATE);
    let player = TimelinePlayer::new(Arc::new(project.clone()), Some((output, sink)), || {});
    assert!(wait_until("the first fill", || buffer_full(&device)));
    (player, device)
}

#[test]
fn edits_while_paused_are_heard_from_the_first_sample() {
    // Paused at the start of a clip, the user adds a fade in and presses Play: the
    // fade starts right away, not after the half second that was buffered.
    let plain = one_clip(0.0, 3.0, |_| {});
    let (mut player, mut device) = paused_player(&plain);
    let faded = one_clip(0.0, 3.0, |c| c.audio.fade_in = Time::from_seconds(1.0));
    assert_eq!(audio_change(&plain, &faded), AudioChange::Settings);
    player.set_project(Arc::new(faded.clone()));
    assert!(
        refilled_after_clear(&mut device, "the buffered audio is mixed again"),
        "the paused mixer replaces the buffered audio"
    );
    player.play();
    let heard = play_out(&mut device, 1.0);
    let expected = render(&mut OfflineMixer::new(Arc::new(faded), RATE), 0.0, 1.0, 480);
    let difference = max_difference(&heard, &expected);
    assert!(difference < 1e-6, "differs by {difference}");
    assert!(
        rms_at(&heard, 0.0, 0.1) < rms_at(&heard, 0.4, 0.5) * 0.5,
        "fading in"
    );
}

#[test]
fn leveling_measured_while_paused_is_heard_from_the_first_sample() {
    // A long clip takes a while to measure: the paused mixer has buffered it
    // unleveled by then and mixes it again once the measurement is there.
    let project = {
        let mut project = Project::default();
        let item = add_media(&mut project, 1, tone(587, 60));
        let mut clip = audio_clip(&item, 0.0, 60.0);
        clip.audio.effects.leveling = Some(Leveling { target_lufs: -10.0 });
        project.timeline.insert_clip(0, clip).unwrap();
        project
    };
    let key = AnalysisKey::of(&project, &project.timeline.tracks[0].clips[0]).unwrap();
    let (mut player, mut device) = paused_player(&project);
    assert!(wait_until("the measurement", || {
        player.audio_analysis().get(&key).is_some()
    }));
    assert!(
        refilled_after_clear(&mut device, "the leveled audio is buffered"),
        "the paused mixer mixes the clip again once it is measured"
    );
    player.play();
    let heard = play_out(&mut device, 0.6);
    let expected = render(
        &mut OfflineMixer::new(Arc::new(project), RATE),
        0.0,
        0.6,
        480,
    );
    let difference = max_difference(&heard, &expected);
    assert!(difference < 1e-6, "differs by {difference}");
}

#[test]
fn clips_ahead_are_measured_before_they_play() {
    // Playback asks for the measurements of the clips ahead: a leveled clip starting
    // later plays leveled from its first sample, also right after a project opens.
    let mut project = Project::default();
    let music = add_media(&mut project, 1, tone(220, 4));
    let voice = add_media(&mut project, 2, tone(659, 4));
    project
        .timeline
        .insert_clip(0, audio_clip(&music, 0.0, 3.0))
        .unwrap();
    project.timeline.add_track(1);
    let mut later = audio_clip(&voice, 1.5, 1.5);
    later.audio.effects.leveling = Some(Leveling { target_lufs: -12.0 });
    project.timeline.insert_clip(1, later).unwrap();
    let key = AnalysisKey::of(&project, &project.timeline.tracks[1].clips[0]).unwrap();

    let (mut player, mut device) = paused_player(&project);
    assert!(
        wait_until("the measurement ahead", || {
            player.audio_analysis().get(&key).is_some()
        }),
        "the clip 1.5 s ahead is measured while paused at the start"
    );
    player.play();
    let heard = play_out(&mut device, 3.0);
    let expected = render(
        &mut OfflineMixer::new(Arc::new(project), RATE),
        0.0,
        3.0,
        480,
    );
    let difference = max_difference(&heard, &expected);
    assert!(difference < 1e-6, "differs by {difference}");
}

#[test]
fn pausing_after_leveling_arrived_while_playing_keeps_the_buffer() {
    // The voice's leveling is measured while it plays: it starts unleveled and glides
    // to its level. Pausing later, after that part has played, has nothing to mix
    // again: Play continues seamlessly (the ducked music stays ducked).
    let project = {
        let mut project = Project::default();
        let music = add_media(&mut project, 1, tone(220, 4));
        let voice = add_media(&mut project, 2, tone(698, 40));
        project
            .timeline
            .insert_clip(0, audio_clip(&music, 0.0, 4.0))
            .unwrap();
        project.timeline.tracks[0].ducking = Some(Ducking::default());
        project.timeline.add_track(1);
        let mut clip = audio_clip(&voice, 0.0, 40.0);
        // Measuring runs the noise removal over all 40 s: that takes much longer than
        // mixing the first half second.
        clip.audio.effects.noise_removal = Some(NoiseRemoval { amount: 0.5 });
        clip.audio.effects.leveling = Some(Leveling { target_lufs: -16.0 });
        project.timeline.insert_clip(1, clip).unwrap();
        project
    };
    let key = AnalysisKey::of(&project, &project.timeline.tracks[1].clips[0]).unwrap();
    let (output, sink, mut device) = ct_audio::manual_output(RATE);
    let mut player = TimelinePlayer::new(Arc::new(project.clone()), Some((output, sink)), || {});
    // Playing before the mixer has even started.
    player.play();
    assert!(wait_until("the measurement", || {
        player.audio_analysis().get(&key).is_some()
    }));
    let cleared = device.cleared_at();
    let mut heard = play_out(&mut device, 2.0);
    player.pause();
    // The mixer looks at a paused output every few milliseconds.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        device.cleared_at(),
        cleared,
        "pausing keeps the buffered audio"
    );
    player.play();
    heard.extend(play_out(&mut device, 1.0));

    let expected = render(
        &mut OfflineMixer::new(Arc::new(project), RATE),
        0.0,
        3.0,
        480,
    );
    let start = 2 * RATE as usize / 10; // 0.1 s of interleaved stereo
    assert!(
        max_difference(&heard[..start], &expected[..start]) > 0.01,
        "the voice started unleveled (measured while playing)"
    );
    // Leveled since the measurement arrived, and continuing exactly after the pause.
    let from = 2 * RATE as usize; // 1 s of interleaved stereo
    let difference = max_difference(&heard[from..], &expected[from..]);
    assert!(difference < 1e-6, "differs by {difference}");
}

/// Integrated loudness and peak (dBFS) of interleaved stereo at `RATE`.
fn loudness_of(samples: &[f32]) -> (f64, f32) {
    let mut meter = LoudnessMeter::new(2, RATE);
    meter.add(samples);
    let loudness = meter.loudness();
    (loudness.integrated_lufs.unwrap(), gain_to_db(loudness.peak))
}

#[test]
fn leveling_and_normalize_measure_after_noise_removal() {
    // The static gain comes after the noise removal, so that is what is measured:
    // the targets are met with noise removal too.
    let rendered = |source: PathBuf, edit: &dyn Fn(&mut Clip)| {
        let mut project = Project::default();
        let item = add_media(&mut project, 1, source);
        let mut clip = audio_clip(&item, 0.0, 3.0);
        edit(&mut clip);
        project.timeline.insert_clip(0, clip).unwrap();
        let mut mixer =
            OfflineMixer::new(Arc::new(project), RATE).with_analysis(AudioAnalysis::new());
        render(&mut mixer, 0.0, 3.0, 480)
    };
    for amount in [1.0, 0.5] {
        let denoise = Some(NoiseRemoval { amount });
        let leveled = rendered(noisy_voice(), &|c| {
            c.audio.effects.noise_removal = denoise;
            c.audio.effects.leveling = Some(Leveling { target_lufs: -16.0 });
        });
        let (lufs, _) = loudness_of(&leveled);
        assert!(
            (lufs + 16.0).abs() < 0.05,
            "leveled to {lufs} LUFS ({amount})"
        );
        for source in [noisy_voice(), tone(500, 4)] {
            let normalized = rendered(source, &|c| {
                c.audio.effects.noise_removal = denoise;
                c.audio.effects.normalize = Some(Normalize { peak_db: -1.0 });
            });
            let (_, peak) = loudness_of(&normalized);
            assert!(
                (peak + 1.0).abs() < 0.01,
                "normalized to {peak} dBFS ({amount})"
            );
        }
    }
}

#[test]
fn changing_noise_removal_while_playing_levels_anew() {
    let project = |amount: f32| {
        let mut project = Project::default();
        let item = add_media(&mut project, 1, noisy_voice());
        let mut clip = audio_clip(&item, 0.0, 3.0);
        clip.audio.effects.noise_removal = Some(NoiseRemoval { amount });
        clip.audio.effects.leveling = Some(Leveling { target_lufs: -16.0 });
        project.timeline.insert_clip(0, clip).unwrap();
        Arc::new(project)
    };
    let key = |p: &Project| AnalysisKey::of(p, &p.timeline.tracks[0].clips[0]).unwrap();
    let (half, full) = (project(0.5), project(1.0));
    assert_ne!(key(&half), key(&full));
    let analysis = AudioAnalysis::new();
    for p in [&half, &full] {
        analysis.get_blocking(&key(p));
    }
    let mut live = OfflineMixer::for_playback(half, RATE).with_analysis(analysis.clone());
    render(&mut live, 0.0, 1.0, 480);
    assert_eq!(audio_change(live.project(), &full), AudioChange::Settings);
    live.update_project(full.clone());
    let after = render(&mut live, 1.0, 1.0, 480);
    // Once the gain has glided (50 ms) to the new measurement, the clip sounds as if
    // it had been denoised fully all along.
    let mut export = OfflineMixer::new(full, RATE).with_analysis(analysis);
    let expected = render(&mut export, 0.0, 2.0, 480);
    let settled = RATE as usize / 10 * 2;
    let difference = max_difference(&after[settled..], &expected[expected.len() / 2 + settled..]);
    assert!(difference < 1e-5, "differs by {difference}");
}

#[test]
fn levels_up_to_full_scale_pass_unchanged() {
    // Normalized to 0 dBFS, the peak is at full scale.
    let normalized = mix(
        &one_clip(0.0, 1.0, |c| {
            c.audio.effects.normalize = Some(Normalize { peak_db: 0.0 });
        }),
        1.0,
        480,
    );
    let (_, peak) = loudness_of(&normalized);
    assert!(peak.abs() < 0.01, "peak {peak} dBFS");
    // A clip peaking at -0.1 dBFS is not touched.
    let plain = mix(&one_clip(0.0, 1.0, |_| {}), 1.0, 480);
    let gain = 0.989 / 0.125;
    let loud = mix(
        &one_clip(0.0, 1.0, |c| c.audio.volume.value = gain),
        1.0,
        480,
    );
    for (a, b) in loud.iter().zip(&plain) {
        assert!((a - b * gain).abs() < 1e-6, "{a} instead of {}", b * gain);
    }
    // Overloads are lowered to full scale.
    let mut project = one_clip(0.0, 1.0, |c| c.audio.volume.value = gain);
    project.timeline.add_track(1);
    let item = project.media[0].clone();
    let mut second = audio_clip(&item, 0.0, 1.0);
    second.audio.volume.value = gain;
    project.timeline.insert_clip(1, second).unwrap();
    let summed = mix(&project, 1.0, 480);
    let peak = summed.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak <= 1.0 && peak > 0.99, "peak {peak}");
}
