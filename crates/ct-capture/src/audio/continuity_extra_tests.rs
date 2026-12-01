//! Policy characterization and variable-block controls, using generated PCM only.
use super::*;

#[path = "continuity_extra_tests/fixture.rs"]
mod fixture;

#[test]
fn credible_128_frame_loss_retains_its_device_time_silence() {
    fixture::assert_recording(48_000, &[128; 16], &[6], false);
}

#[test]
fn credible_240_frame_loss_retains_its_device_time_silence() {
    fixture::assert_recording(48_000, &[240; 16], &[6], false);
}

#[test]
fn credible_241_frame_loss_above_five_ms_retains_its_device_time_silence() {
    fixture::assert_recording(48_000, &[241; 16], &[6], false);
}

#[test]
fn short_packet_loss_remains_visible_across_a_packet_size_change() {
    let mut larger_following = vec![128; 7];
    larger_following.extend([1024; 8]);
    fixture::assert_recording(48_000, &larger_following, &[6], false);
    let mut smaller_following = vec![1024; 6];
    smaller_following.extend([128; 9]);
    fixture::assert_recording(48_000, &smaller_following, &[6], false);
}

#[test]
fn credible_96000_hz_short_packet_loss_retains_its_device_time_silence() {
    fixture::assert_recording(96_000, &[128; 16], &[6], false);
}

#[test]
fn variable_48000_hz_packets_keep_exact_pcm_under_delivery_jitter() {
    fixture::assert_recording(
        48_000,
        &[127, 113, 480, 511, 240, 441, 160, 1024].repeat(8),
        &[],
        false,
    );
}

#[test]
fn variable_44100_hz_packets_keep_exact_pcm_under_delivery_jitter() {
    fixture::assert_recording(
        44_100,
        &[127, 113, 480, 511, 240, 441, 160, 1024].repeat(8),
        &[],
        false,
    );
}

#[test]
fn variable_44100_hz_packets_keep_exact_pcm_after_a_provisional_ahead_origin() {
    // The first receipt has the smallest delay. No later receipt can prove that
    // origin late; its one fixed latency is part of this fixture's expected map.
    fixture::assert_recording(
        44_100,
        &[127, 113, 480, 511, 240, 441, 160, 1024].repeat(8),
        &[],
        true,
    );
}
