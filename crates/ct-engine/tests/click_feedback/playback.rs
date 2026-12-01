use super::*;
use std::time::{Duration, Instant};

fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "audio worker did not settle");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn enabling_feedback_while_paused_replaces_the_buffer_before_play() {
    let enabled = project("paused");
    let mut disabled = enabled.clone();
    disabled.timeline.tracks[0].clips[0].cursor.click_sound = None;
    let (output, sink, mut device) = ct_audio::manual_output(RATE);
    let mut player =
        ct_engine::TimelinePlayer::new(Arc::new(disabled), Some((output, sink)), || {});
    let chunk = ct_engine::mixer::CHUNK_FRAMES;
    wait(|| device.ready_frames() + chunk > device.capacity_frames());
    player.set_project(Arc::new(enabled.clone()));
    let mut silence = vec![1.0; chunk * 2];
    wait(|| {
        device.pull(&mut silence);
        assert!(silence.iter().all(|sample| *sample == 0.0));
        device.cleared_at() > 0 && device.ready_frames() + chunk > device.capacity_frames()
    });
    player.play();
    let mut heard = vec![0.0; RATE as usize * 2];
    for block in heard.chunks_mut(chunk * 2) {
        wait(|| device.ready_frames() >= block.len() / 2);
        device.pull(block);
    }
    let expected = audio(&enabled, 0.0, 1.0, chunk);
    assert!(energy(&heard, 0.25, 0.29) > 0.001);
    assert!(difference(&heard, &expected) < 1e-6);
}
