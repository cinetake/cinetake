//! Explicit generated source replacement, without an audio device.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ct_audio::ManualDevice;
use ct_engine::TimelinePlayer;
use ct_engine::audio_analysis::{AnalysisKey, AudioAnalysis};
use ct_engine::mixer::{self, MixerCmd};
use ct_model::{Project, Time};

#[path = "analysis_freshness/support.rs"]
mod source;

fn key(project: &Project) -> AnalysisKey {
    AnalysisKey::of(project, &project.timeline.tracks[0].clips[0]).unwrap()
}

fn wait(mut ready: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !ready() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

fn refill(device: &mut ManualDevice) -> bool {
    wait(|| {
        // A paused callback discards samples marked stale but keeps current ones.
        device.pull(&mut [0.0; 16]);
        device.ready_frames() >= 480
    })
}

#[test]
fn new_player_measurements_do_not_inherit_another_owners_old_source_gain() {
    let fixture = source::Fixture::new();
    fixture.write(0.125);
    let project = fixture.project();
    let key = key(&project);
    let old = AudioAnalysis::shared().get_blocking(&key);
    assert_eq!(old.peak, 0.125);
    fixture.write(0.03125);
    fixture.assert_decoded_peak([0.03125, 0.015625]);
    let player = TimelinePlayer::new(Arc::new(project), None, || {});
    assert_eq!(player.audio_analysis().get_blocking(&key).peak, 0.03125);
    assert_eq!(AudioAnalysis::shared().get(&key).unwrap().peak, 0.125);
}

#[test]
fn explicit_same_project_reload_replaces_only_the_selected_analysis_context() {
    let fixture = source::Fixture::new();
    fixture.write(0.125);
    let project = Arc::new(fixture.project());
    let key = key(&project);
    let mut player = TimelinePlayer::new(project.clone(), None, || {});
    let previous = player.audio_analysis().clone();
    assert_eq!(previous.get_blocking(&key).peak, 0.125);
    fixture.write(0.03125);
    fixture.assert_decoded_peak([0.03125, 0.015625]);
    player.reload_sources(project);
    assert_eq!(player.audio_analysis().get_blocking(&key).peak, 0.03125);
    assert_eq!(
        previous.get(&key).unwrap().peak,
        0.125,
        "late work belonging to the old owner must retain its old context"
    );
}

#[test]
fn public_reload_discards_old_queued_samples_and_reopens_identical_source_path() {
    let fixture = source::Fixture::new();
    fixture.write(0.125);
    let mut project = fixture.project();
    project.timeline.tracks[0].clips[0].audio.effects.normalize = None;
    // Use an ordinary group too; its nested reader must be discarded.
    let project = Arc::new(source::group(project, None));
    let (output, sink, mut device) = ct_audio::manual_output(48_000);
    let mut player = TimelinePlayer::new(project.clone(), Some((output, sink)), || {});
    assert!(wait(|| device.ready_frames() == device.capacity_frames()));
    let before = device.cleared_at();
    fixture.write(-0.03125);
    fixture.assert_decoded_peak([0.03125, 0.015625]);
    player.reload_sources(project);
    let cleared = wait(|| device.cleared_at() > before);
    let filled = cleared && refill(&mut device);
    let mut actual = [0.0; 960];
    if filled {
        player.play();
        device.pull(&mut actual);
        player.pause();
    }
    drop(player); // Complete generated worker cleanup before fixture assertions.
    assert!(
        cleared,
        "an explicit equal-model reload must mark old sink samples discarded"
    );
    assert!(filled);
    assert_samples(&actual, 0.03125);
}

struct Worker {
    commands: crossbeam_channel::Sender<MixerCmd>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.commands.send(MixerCmd::Quit);
        if let Some(thread) = self.thread.take() {
            let joined = thread.join();
            if !std::thread::panicking() {
                joined.expect("generated mixer worker returned");
            }
        }
    }
}

#[test]
fn actual_reload_command_uses_its_private_measurement_after_clearing_queued_audio() {
    let fixture = source::Fixture::new();
    fixture.write(0.125);
    let project = Arc::new(fixture.project());
    let key = key(&project);
    assert_eq!(AudioAnalysis::shared().get_blocking(&key).peak, 0.125);
    let (output, sink, mut device) = ct_audio::manual_output(48_000);
    let (commands, receiver) = crossbeam_channel::unbounded();
    let initial = project.clone();
    let thread = std::thread::spawn(move || mixer::run(initial, Time::ZERO, sink, receiver));
    let worker = Worker {
        commands,
        thread: Some(thread),
    };
    assert!(wait(|| device.ready_frames() == device.capacity_frames()));
    let before = device.cleared_at();
    fixture.write(-0.03125);
    fixture.assert_decoded_peak([0.03125, 0.015625]);
    let analysis = AudioAnalysis::new();
    assert_eq!(analysis.get_blocking(&key).peak, 0.03125);
    worker
        .commands
        .send(MixerCmd::ReloadSources {
            project,
            at: Time::ZERO,
            analysis,
        })
        .unwrap();
    let cleared = wait(|| device.cleared_at() > before);
    let filled = cleared && refill(&mut device);
    let mut actual = [0.0; 960];
    if filled {
        output.set_paused(false);
        device.pull(&mut actual);
        output.set_paused(true);
    }
    drop(worker);
    assert!(
        cleared,
        "the worker must apply the reload even for an identical model"
    );
    assert!(filled);
    assert_samples(&actual, 10.0_f32.powf(-12.0 / 20.0));
    assert_eq!(AudioAnalysis::shared().get(&key).unwrap().peak, 0.125);
}

fn assert_samples(actual: &[f32], left: f32) {
    assert_samples_from(actual, left, 0);
}

fn assert_samples_from(actual: &[f32], left: f32, from: usize) {
    let mut peak = [0.0_f32; 2];
    for (index, pair) in actual.as_chunks::<2>().0.iter().enumerate() {
        let expected = if (from + index) % 48 < 24 {
            -left
        } else {
            left
        };
        assert!(
            (pair[0] - expected).abs() < 1e-5,
            "left sample {index}: {pair:?}"
        );
        assert!(
            (pair[1] - expected * 0.5).abs() < 1e-5,
            "right sample {index}: {pair:?}"
        );
        for channel in 0..2 {
            peak[channel] = peak[channel].max(pair[channel].abs());
        }
    }
    source::near(
        peak,
        [left, left * 0.5],
        "current generated source after discard",
    );
}

#[test]
fn public_reload_preserves_nonzero_clock_and_playing_state() {
    const START: i64 = 1_337;
    for playing in [false, true] {
        let fixture = source::Fixture::new();
        fixture.write(0.125);
        let mut project = fixture.project();
        project.timeline.tracks[0].clips[0].audio.effects.normalize = None;
        let project = Arc::new(source::group(project, None));
        let (output, sink, mut device) = ct_audio::manual_output(48_000);
        let mut player = TimelinePlayer::new(project.clone(), Some((output, sink)), || {});
        assert!(wait(|| device.ready_frames() == device.capacity_frames()));
        let first_clear = device.cleared_at();
        let at = Time::from_samples(START, 48_000);
        player.seek(at);
        assert!(wait(|| device.cleared_at() > first_clear));
        assert!(wait(|| {
            device.pull(&mut [0.0; 16]);
            device.ready_frames() == device.capacity_frames()
        }));
        let before = device.cleared_at();
        if playing {
            player.play();
        }
        // A manual output advances only when this test pulls: playing and paused
        // states can therefore be checked at exactly the same nonzero position.
        assert_eq!(player.position(), at);
        fixture.write(-0.03125);
        fixture.assert_decoded_peak([0.03125, 0.015625]);
        player.reload_sources(project);
        let retained_clock = player.position();
        let retained_playing = player.is_playing();
        player.pause(); // Keep the refill oracle independent of callback progress.
        let cleared = wait(|| device.cleared_at() > before);
        let filled = cleared && refill(&mut device);
        let mut actual = [0.0; 960];
        if filled {
            player.play();
            device.pull(&mut actual);
            player.pause();
        }
        drop(player);
        assert_eq!(
            retained_clock, at,
            "source reload cannot move the playback clock"
        );
        assert_eq!(
            retained_playing, playing,
            "source reload cannot pause or start playback"
        );
        assert!(cleared && filled);
        assert_samples_from(&actual, 0.03125, START as usize);
    }
}
