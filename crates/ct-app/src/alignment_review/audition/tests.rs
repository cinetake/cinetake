use super::*;
use ct_model::{Clip, ClipSource, MediaId, MediaItem};
use std::time::{Duration, Instant};

use crate::test_failure_artifacts::FailureArtifacts;

fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(
            Instant::now() < deadline,
            "owned audition worker did not retire"
        );
        std::thread::yield_now();
    }
}

fn sample(frame: usize) -> [f32; 2] {
    [
        (frame % 97) as f32 / 4_096.0,
        -(frame as i32 % 113) as f32 / 8_192.0,
    ]
}

fn pair(rate: u32, frames: usize) -> Arc<PreparedPair> {
    Arc::new(PreparedPair {
        original: (0..frames).flat_map(sample).collect(),
        aligned: (0..frames).flat_map(|n| sample(n + 37)).collect(),
        rate,
        frames,
        window: Time::ZERO..Time::from_samples(frames as i64, rate),
    })
}

#[test]
fn device_grid_ceil_anchors_limits_and_nondivisor_refusal_are_literal() {
    for (rate, step) in [(44_100, 16_000), (48_000, 14_700), (192_000, 3_675)] {
        let range = frame_window(&(Time(1)..Time(2_049 * step + 1)), rate).unwrap();
        assert_eq!(range.first, 1);
        assert_eq!(range.frames, 2_049);
        assert_eq!(range.window, Time(step)..Time(2_050 * step));
        assert_eq!(range.window.start.to_samples(rate), 1);
        assert_eq!(range.window.end.to_samples(rate), 2_050);
        let at_limit = frame_window(&(Time(1)..Time(7_056_000_001)), rate).unwrap();
        assert_eq!(at_limit.frames, rate as usize * 10);
    }
    for rate in [0, 7_999, 16_001, 192_001] {
        assert!(matches!(
            frame_window(&(Time::ZERO..Time::from_millis(10)), rate),
            Err(Error::UnsupportedRate(actual)) if actual == rate
        ));
    }
    for window in [
        Time(-1)..Time(1),
        Time(1)..Time(1),
        Time::ZERO..Time(7_056_000_001),
    ] {
        assert!(matches!(
            frame_window(&window, 48_000),
            Err(Error::InvalidWindow)
        ));
    }
    assert!(matches!(
        frame_window(&(Time(i64::MAX - 1)..Time(i64::MAX)), 48_000),
        Err(Error::InvalidWindow | Error::TimeOverflow)
    ));
}

#[test]
fn manual_pair_mode_switch_clears_queued_previous_samples() {
    let (device_output, sink, mut device) = ct_audio::manual_output(48_000);
    let mut output = Output::from_parts(device_output, sink).unwrap();
    let data = pair(48_000, 23);
    output.start(data.clone(), Mode::Original).unwrap();
    assert_eq!(output.played_frames(), 0);
    // All original samples are still queued when the real sink is switched.
    output.start(data.clone(), Mode::Aligned).unwrap();
    let mut heard = vec![0.0; 46];
    device.pull(&mut heard);
    assert_eq!(heard, data.aligned);
    assert_eq!(output.played_frames(), 23);
    assert!(!output.update());
    assert!(!output.is_playing());
    assert_eq!(output.played_frames(), 23);
    output.start(data.clone(), Mode::Original).unwrap();
    let mut original = vec![0.0; 46];
    device.pull(&mut original);
    assert_eq!(original, data.original);
    output.stop();
    let mut silence = [1.0; 46];
    device.pull(&mut silence);
    assert_eq!(silence, [0.0; 46]);
}

#[test]
fn manual_partial_pushes_and_unpadded_tail_are_all_heard_before_stop() {
    let (device_output, sink, mut device) = ct_audio::manual_output(8_000);
    let mut output = Output::from_parts(device_output, sink).unwrap();
    let data = pair(8_000, device.capacity_frames() + 2_049);
    output.start(data.clone(), Mode::Original).unwrap();
    assert!(
        output.queued < data.frame_count(),
        "the real ring limits the first push"
    );
    let mut heard = Vec::new();
    while heard.len() < data.original.len() {
        let frames = 257.min((data.original.len() - heard.len()) / 2);
        let mut block = vec![0.0; frames * 2];
        device.pull(&mut block);
        heard.extend(block);
        if heard.len() < data.original.len() {
            assert!(output.update(), "queued tail still owns playback");
        }
    }
    assert_eq!(heard, data.original);
    assert_eq!(output.played_frames(), data.frame_count());
    assert!(!output.update());
    let mut after = [1.0; 14];
    device.pull(&mut after);
    assert_eq!(after, [0.0; 14]);
}

#[test]
fn enqueue_completion_does_not_stop_before_the_device_drains() {
    let (device_output, sink, mut device) = ct_audio::manual_output(48_000);
    let mut output = Output::from_parts(device_output, sink).unwrap();
    let data = pair(48_000, 2_049);
    output.start(data.clone(), Mode::Original).unwrap();
    assert_eq!(output.queued, 2_049);
    assert!(output.update());
    assert_eq!(output.played_frames(), 0);
    let mut prefix = vec![0.0; 2_048 * 2];
    device.pull(&mut prefix);
    assert_eq!(prefix, data.original[..4_096]);
    assert!(output.update());
    let mut last = [0.0; 2];
    device.pull(&mut last);
    assert_eq!(last, data.original[4_096..]);
    assert!(!output.update());
}

#[test]
fn mismatch_and_unsupported_output_rates_never_play() {
    let (device_output, sink, mut device) = ct_audio::manual_output(44_100);
    let mut output = Output::from_parts(device_output, sink).unwrap();
    assert!(matches!(
        output.start(pair(48_000, 16), Mode::Original),
        Err(Error::RateMismatch {
            expected: 44_100,
            actual: 48_000
        })
    ));
    let mut silence = [1.0; 32];
    device.pull(&mut silence);
    assert_eq!(silence, [0.0; 32]);
    let (device_output, sink, mut device) = ct_audio::manual_output(16_001);
    assert!(matches!(
        Output::from_parts(device_output, sink),
        Err(Error::UnsupportedRate(16_001))
    ));
    device.pull(&mut silence);
    assert_eq!(silence, [0.0; 32]);
}

#[test]
fn completed_worker_cancellation_still_refuses_publication_after_join() {
    let request = RenderRequest {
        original: Arc::new(Project::default()),
        aligned: Arc::new(Project::default()),
        window: Time::ZERO..Time::from_millis(20),
        rate: 48_000,
    };
    let mut job = RenderJob::spawn(request, Arc::new(|| {})).unwrap();
    wait(|| job.is_finished());
    job.cancel();
    assert!(matches!(job.try_finish(), Some(Err(Error::Cancelled))));
    assert!(job.thread.is_none());
    assert!(job.try_finish().is_none());
}

#[test]
fn dropping_owned_job_cancels_and_joins_instead_of_detaching() {
    let cancelled = Arc::new(AtomicBool::new(false));
    let signal = cancelled.clone();
    let closed = Arc::new(AtomicBool::new(false));
    let witness = closed.clone();
    let (send, result) = sync_channel(1);
    let thread = std::thread::spawn(move || {
        while !signal.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
        let _ = send.send(Err(Error::Cancelled));
        witness.store(true, Ordering::Release);
    });
    let job = RenderJob {
        cancelled,
        result,
        thread: Some(thread),
    };
    assert!(!closed.load(Ordering::Acquire));
    drop(job);
    assert!(closed.load(Ordering::Acquire));
}

fn stereo_fixture(directory: &FailureArtifacts) -> (Project, Vec<f32>) {
    let values: Vec<f32> = (0..8_192).flat_map(sample).collect();
    let bytes = (values.len() * 4) as u32;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&3_u16.to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&48_000_u32.to_le_bytes());
    wav.extend_from_slice(&384_000_u32.to_le_bytes());
    wav.extend_from_slice(&8_u16.to_le_bytes());
    wav.extend_from_slice(&32_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&bytes.to_le_bytes());
    for value in &values {
        wav.extend_from_slice(&value.to_le_bytes());
    }
    let path = directory.path().join("literal-stereo.wav");
    std::fs::write(&path, &wav).unwrap();
    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.audio.len(), 1);
    assert_eq!(info.audio[0].index, 0);
    assert_eq!(info.audio[0].channels, 2);
    assert_eq!(info.audio[0].sample_rate, 48_000);
    let mut project = Project::default();
    project.timeline.tracks[0].magnetic = false;
    project.media.push(MediaItem {
        id: MediaId(1),
        name: "generated".into(),
        path,
        info,
        cursor: None,
        provenance: None,
    });
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_samples(8_192, 48_000),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                },
                Time::ZERO,
                Some(Time::from_samples(8_192, 48_000)),
            ),
        )
        .unwrap();
    (project, values)
}

#[test]
fn actual_worker_renders_both_projects_with_literal_shift_and_device_crop() {
    let directory = FailureArtifacts::new("ct-e20-audition-");
    let (original, values) = stereo_fixture(&directory);
    let mut aligned = original.clone();
    aligned.timeline.tracks[0].clips[0].start = Time::from_samples(257, 48_000);
    aligned.timeline.validate().unwrap();
    let mut job = RenderJob::spawn(
        RenderRequest {
            original: Arc::new(original.clone()),
            aligned: Arc::new(aligned),
            // Both anchors are one tick past a device sample: retain1..2050.
            window: Time(1)..Time(2_049 * 14_700 + 1),
            rate: 48_000,
        },
        Arc::new(|| {}),
    )
    .unwrap();
    wait(|| job.is_finished());
    let rendered = job.try_finish().unwrap().unwrap();
    assert!(job.thread.is_none());
    assert_eq!(rendered.frame_count(), 2_049);
    assert_eq!(rendered.window(), Time(14_700)..Time(2_050 * 14_700));
    for frame in 0..2_049 {
        let source = frame + 1;
        assert_eq!(
            &rendered.original[frame * 2..frame * 2 + 2],
            &values[source * 2..source * 2 + 2],
            "original frame{frame}"
        );
        let expected = if source < 257 {
            [0.0; 2]
        } else {
            sample(source - 257)
        };
        assert_eq!(
            rendered.aligned[frame * 2..frame * 2 + 2],
            expected,
            "aligned frame{frame}"
        );
    }
    let (device_output, sink, mut device) = ct_audio::manual_output(48_000);
    let mut output = Output::from_parts(device_output, sink).unwrap();
    let rendered = Arc::new(rendered);
    for mode in [Mode::Original, Mode::Aligned] {
        output.start(rendered.clone(), mode).unwrap();
        let mut heard = vec![0.0; 4_098];
        device.pull(&mut heard);
        assert_eq!(heard, rendered.samples(mode));
        assert!(!output.update());
    }
    drop(output);
    drop(job);
    assert_eq!(original.timeline.tracks[0].clips[0].start, Time::ZERO);
    directory.close().unwrap();
}
