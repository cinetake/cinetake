//! Channel mapping and the voice equalizer in every mixer path: playback and export,
//! the checked mixer, and the loudness measurement that leveling uses.

use super::*;
use crate::mixer::track_bus::tests::fixture::{Fixture, near};
use ct_audio::dsp::LoudnessMeter;
use ct_model::audio::{Equalizer, Leveling};
use std::f32::consts::TAU;

const RATE: u32 = 48_000;

fn tone(hz: f32, amplitude: f32, frame: usize) -> f32 {
    amplitude * (TAU * hz * frame as f32 / RATE as f32).sin()
}

fn set_audio(project: &mut Project, f: impl FnOnce(&mut AudioProps)) {
    f(&mut project.timeline.tracks[0].clips[0].audio);
}

/// Renders `frames` from `from` in pulls of `pull` frames, like an export.
fn render(project: &Project, from: usize, frames: usize, pull: usize) -> Vec<f32> {
    let mut mixer =
        OfflineMixer::new(Arc::new(project.clone()), RATE).with_analysis(AudioAnalysis::new());
    render_with(&mut mixer, from, frames, pull)
}

fn render_with(mixer: &mut OfflineMixer, from: usize, frames: usize, pull: usize) -> Vec<f32> {
    let mut out = vec![99.0; frames * 2];
    for start in (0..frames).step_by(pull) {
        let end = (start + pull).min(frames);
        mixer.render(
            Time::from_samples((from + start) as i64, RATE),
            &mut out[start * 2..end * 2],
        );
    }
    out
}

fn checked(project: &Project, frames: usize, pull: usize) -> Vec<f32> {
    let mut mixer = CheckedMixer::new(Arc::new(project.clone())).unwrap();
    let mut out = vec![99.0; frames * 2];
    for start in (0..frames).step_by(pull) {
        let end = (start + pull).min(frames);
        mixer
            .render_interruptible(start as u64, &mut out[start * 2..end * 2], || false)
            .unwrap();
    }
    out
}

/// Magnitude of the `hz` component of channel `channel` of `samples` (a whole number
/// of its periods long).
fn magnitude(samples: &[f32], channel: usize, hz: f32) -> f64 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, frame) in samples.as_chunks::<2>().0.iter().enumerate() {
        let phase = (TAU as f64) * hz as f64 * i as f64 / RATE as f64;
        re += frame[channel] as f64 * phase.cos();
        im += frame[channel] as f64 * phase.sin();
    }
    2.0 * (re * re + im * im).sqrt() / (samples.len() / 2) as f64
}

/// Left: a 440 Hz tone; right: a quieter 1.1 kHz tone.
fn two_tones() -> Fixture {
    Fixture::new(24_000, |i| [tone(440.0, 0.5, i), tone(1_100.0, 0.2, i)])
}

#[test]
fn channel_modes_map_the_source_before_the_effects_in_normal_and_checked_mixing() {
    let fixture = two_tones();
    let stereo = fixture.project();
    near(&render(&stereo, 0, 24_000, 480), &fixture.source, 0.0);
    type Map = fn([f32; 2]) -> [f32; 2];
    let modes: [(ChannelMode, Map); 3] = [
        (ChannelMode::LeftToBoth, |[l, _]| [l, l]),
        (ChannelMode::RightToBoth, |[_, r]| [r, r]),
        (ChannelMode::MonoSum, |[l, r]| [0.5 * (l + r); 2]),
    ];
    for (mode, map) in modes {
        let mut project = fixture.project();
        set_audio(&mut project, |audio| audio.channels = mode);
        let expected: Vec<f32> = fixture
            .source
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|frame| map(*frame))
            .collect();
        let normal = render(&project, 0, 24_000, 480);
        near(&normal, &expected, 0.0);
        near(&checked(&project, 24_000, 241), &normal, 0.0);
    }
    // Left to both duplicates the left channel; the mono sum is the average.
    let mut left = fixture.project();
    set_audio(&mut left, |audio| audio.channels = ChannelMode::LeftToBoth);
    let out = render(&left, 0, 24_000, 480);
    assert!(out.as_chunks::<2>().0.iter().all(|[l, r]| l == r));
    assert!((magnitude(&out[..], 1, 440.0) - 0.5).abs() < 1e-3);
    assert!(magnitude(&out[..], 1, 1_100.0) < 1e-3);
    let mut mono = fixture.project();
    set_audio(&mut mono, |audio| audio.channels = ChannelMode::MonoSum);
    let out = render(&mono, 0, 24_000, 480);
    for channel in 0..2 {
        assert!((magnitude(&out, channel, 440.0) - 0.25).abs() < 1e-3);
        assert!((magnitude(&out, channel, 1_100.0) - 0.1).abs() < 1e-3);
    }
}

#[test]
fn a_channel_mode_changes_while_playing_without_reopening_the_file() {
    let fixture = two_tones();
    let project = fixture.project();
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), RATE);
    render_with(&mut mixer, 0, 4_800, 480);
    let opened = SOURCES_OPENED.get();
    let mut changed = project.clone();
    set_audio(&mut changed, |audio| {
        audio.channels = ChannelMode::RightToBoth
    });
    assert_eq!(audio_change(&project, &changed), AudioChange::Settings);
    mixer.update_project(Arc::new(changed));
    // What the voice read ahead keeps the old mapping; later audio has the new one.
    let out = render_with(&mut mixer, 4_800, 9_600, 480);
    assert_eq!(SOURCES_OPENED.get(), opened, "the voice plays on");
    let late = &out[4_800 * 2..];
    assert!(late.as_chunks::<2>().0.iter().all(|[l, r]| l == r));
    assert!(magnitude(late, 0, 1_100.0) > 0.19);
}

/// 30 Hz rumble under a 1 kHz tone, on both channels.
fn rumble_and_voice() -> Fixture {
    Fixture::new(48_000, |i| {
        let rumble = tone(30.0, 0.3, i);
        let voice = tone(1_000.0, 0.2, i) + 0.05 * (i as f32 * 0.37).sin();
        [rumble + voice, rumble + voice * 0.5]
    })
}

#[test]
fn the_equalizer_removes_rumble_in_normal_and_checked_mixing() {
    let fixture = rumble_and_voice();
    let mut project = fixture.project();
    set_audio(&mut project, |audio| {
        audio.effects.equalizer = Some(Equalizer::default())
    });
    let out = render(&project, 0, 48_000, 480);
    // The last half second: whole periods of both tones.
    let (late, source) = (&out[48_000..], &fixture.source[48_000..]);
    for channel in 0..2 {
        let rumble = magnitude(late, channel, 30.0) / magnitude(source, channel, 30.0);
        assert!(rumble < 0.03, "channel {channel}: rumble kept {rumble}");
        let voice = magnitude(late, channel, 1_000.0) / magnitude(source, channel, 1_000.0);
        assert!(
            (voice - 1.0).abs() < 0.01,
            "channel {channel}: voice {voice}"
        );
    }
    near(&checked(&project, 48_000, 241), &out, 0.0);
}

#[test]
fn equalized_audio_does_not_depend_on_the_chunks_and_starts_over_after_a_seek() {
    let fixture = rumble_and_voice();
    let mut project = fixture.project();
    set_audio(&mut project, |audio| {
        audio.channels = ChannelMode::MonoSum;
        audio.effects.equalizer = Some(Equalizer {
            low_db: 5.0,
            mid_db: -4.0,
            high_db: 3.0,
            ..Default::default()
        });
    });
    let whole = render(&project, 0, 24_000, 24_000);
    for pull in [480, 241, 1_000] {
        assert_eq!(render(&project, 0, 24_000, pull), whole, "pull {pull}");
    }
    // A seek back to 0.125 s: the filters start over there, as on a fresh start
    // there, instead of carrying on with the state of where playback was.
    let mut mixer =
        OfflineMixer::new(Arc::new(project.clone()), RATE).with_analysis(AudioAnalysis::new());
    let played = render_with(&mut mixer, 0, 12_000, 480);
    assert_eq!(played[..], whole[..24_000]);
    mixer.reset();
    let after_seek = render_with(&mut mixer, 6_000, 4_800, 480);
    let fresh = render(&project, 6_000, 4_800, 480);
    assert_eq!(after_seek, fresh);
    assert_ne!(
        whole[12_000..12_000 + 9_600],
        fresh[..],
        "the state from playing up to there differs"
    );
}

#[test]
fn leveling_measures_the_mapped_and_equalized_sound() {
    // A voice recorded on the left channel only.
    let fixture = Fixture::new(96_000, |i| [tone(440.0, 0.1, i), 0.0]);
    let project = fixture.project();
    let key = |f: &dyn Fn(&mut AudioProps)| {
        let mut project = project.clone();
        set_audio(&mut project, f);
        AnalysisKey::of(&project, &project.timeline.tracks[0].clips[0]).unwrap()
    };
    let plain = key(&|_| {});
    let left = key(&|audio| audio.channels = ChannelMode::LeftToBoth);
    let mono = key(&|audio| audio.channels = ChannelMode::MonoSum);
    let boost = Equalizer {
        high_pass: false,
        mid_db: 6.0,
        mid_hz: 440.0,
        ..Default::default()
    };
    let boosted = key(&|audio| audio.effects.equalizer = Some(boost));
    assert_ne!(plain, left);
    assert_ne!(plain, boosted);
    // A flat equalizer passes the sound bit-exact: the same measurement.
    let flat = key(&|audio| {
        audio.effects.equalizer = Some(Equalizer {
            high_pass: false,
            mid_hz: 1_234.0,
            ..Default::default()
        })
    });
    assert_eq!(flat, plain);

    let analysis = AudioAnalysis::new();
    let lufs = |key: &AnalysisKey| analysis.get_blocking(key).integrated_lufs.unwrap();
    // Played on both channels the voice is 3 dB louder; the mono sum halves it.
    assert!((lufs(&left) - lufs(&plain) - 3.01).abs() < 0.05);
    let mono = analysis.get_blocking(&mono);
    assert!((mono.peak - 0.05).abs() < 1e-3, "{}", mono.peak);
    assert!((lufs(&boosted) - lufs(&plain) - 6.0).abs() < 0.1);

    // Leveled, the clip reaches its target with its mapping and equalizer, in the
    // normal and the checked mixer alike.
    let mut leveled = project.clone();
    set_audio(&mut leveled, |audio| {
        audio.channels = ChannelMode::LeftToBoth;
        audio.effects.equalizer = Some(boost);
        audio.effects.leveling = Some(Leveling { target_lufs: -20.0 });
    });
    let out = render(&leveled, 0, 96_000, 480);
    let mut meter = LoudnessMeter::new(2, RATE);
    meter.add(&out);
    let reached = meter.loudness().integrated_lufs.unwrap();
    assert!((reached + 20.0).abs() < 0.2, "{reached} LUFS");
    near(&checked(&leveled, 96_000, 480), &out, 0.0);
}
