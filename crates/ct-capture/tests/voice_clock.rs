//! Narration must preserve source time after missing or overlapping callbacks.

#[path = "common/owned_recording.rs"]
mod owned_recording;

use crossbeam_channel::bounded;
use ct_capture::{RecordingClock, VoiceRecorder, audio::AudioBlock};
use ct_media::AudioDecoder;
use ct_model::Time;
use owned_recording::OwnedRecording;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
enum Spacing {
    Contiguous,
    Missing,
    Overlap,
}

fn payload(block: usize, frames: usize) -> Vec<f32> {
    // Every value is exactly representable by FLAC's integer PCM conversion.
    // Both frame index and channel identity survive decoding independently.
    (0..frames)
        .flat_map(|frame| {
            let value = (block * 1_024 + frame + 1) as f32 / 8_192.0;
            [value, -value * 0.5]
        })
        .collect()
}

fn check(rate: u32, phase_ns: u64, spacing: Spacing) {
    let owned = OwnedRecording::new();
    let path = owned.path().with_extension("mka");
    let (sender, receiver) = bounded(2);
    let clock = RecordingClock::start();
    clock.pause();
    let recorder = VoiceRecorder::from_blocks(receiver, rate, clock.clone(), path.clone()).unwrap();
    recorder.begin();

    let frames = rate as usize / 100;
    let starts = [
        0,
        match spacing {
            Spacing::Contiguous => frames,
            Spacing::Missing => frames * 3,
            Spacing::Overlap => frames - frames / 3,
        },
    ];
    let first_end = Instant::now() + Duration::from_millis(10) + Duration::from_nanos(phase_ns);
    // Preserve the established public synthetic-source contract: generated
    // timestamps can be later than wall time when stop is requested. Only this
    // initial origin is read from the recording clock; all relative placement
    // below is an independent integer-sample oracle.
    let prefix = (clock.at(first_end).unwrap().to_samples(rate) - frames as i64).max(0) as usize;
    let timeline_frames = starts[1] + frames;
    let mut expected = vec![0.0; (prefix + timeline_frames) * 2];
    let mut occupied = vec![false; timeline_frames];
    for (block, start) in starts.into_iter().enumerate() {
        let samples = payload(block, frames);
        for frame in 0..frames {
            let position = start + frame;
            if !occupied[position] {
                let target = (prefix + position) * 2;
                expected[target..target + 2].copy_from_slice(&samples[frame * 2..frame * 2 + 2]);
                occupied[position] = true;
            }
        }
        // WASAPI timestamps have 100 ns precision. Quantize source displacement
        // independently of the sample-index oracle, retaining a fractional origin.
        let delta_100ns = (start as u64 * 10_000_000 + u64::from(rate) / 2) / u64::from(rate);
        sender
            .send(AudioBlock {
                samples,
                received: first_end + Duration::from_nanos(delta_100ns * 100),
            })
            .unwrap();
    }
    let recording = recorder.stop().unwrap();
    drop(sender);
    assert_eq!(recording.path, path);

    let metadata = ct_media::probe(&path).unwrap();
    assert!(metadata.video.is_empty());
    assert_eq!(metadata.audio.len(), 1);
    assert_eq!(metadata.audio[0].codec, "flac");
    let mut decoder = AudioDecoder::open(&path, None, rate, 2).unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    drop(decoder);
    owned.clean();

    assert_eq!(
        actual.len(),
        expected.len(),
        "source-time length: rate={rate}, phase={phase_ns}, spacing={spacing:?}"
    );
    assert_eq!(
        actual, expected,
        "exact source-time PCM: rate={rate}, phase={phase_ns}, spacing={spacing:?}"
    );
    assert_eq!(
        recording.duration,
        Time::from_samples((expected.len() / 2) as i64, rate),
        "duration must match the timestamped samples actually written"
    );
}

fn check_rates(spacing: Spacing) {
    for rate in [44_100, 48_000] {
        for phase in [0, 13_700] {
            check(rate, phase, spacing);
        }
    }
}

#[test]
fn a_missing_narration_callback_leaves_silence_without_moving_later_speech() {
    check_rates(Spacing::Missing);
}

#[test]
fn overlapping_narration_callbacks_do_not_repeat_source_time() {
    check_rates(Spacing::Overlap);
}

#[test]
fn contiguous_narration_callbacks_keep_every_original_sample() {
    check_rates(Spacing::Contiguous);
}
