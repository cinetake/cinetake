//! Independent integer schedules and bounded generated inputs for the endurance test.

use crate::{RecordingClock, audio::AudioBlock, session::SessionMux};
use ct_media::{
    AudioSettings, AudioStream, InputFormat, MediaWriter, RateControl, VideoSettings, VideoStream,
};
use ct_model::{FrameRate, media::stream_title};
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub const NS: u64 = 1_000_000_000;
pub const REC_SECONDS: u64 = 600;
pub const WALL_SECONDS: u64 = 615;
pub const PAUSES: [(u64, u64); 3] = [(120, 125), (305, 310), (590, 595)];
// Explicit active spans are the test's reference, not a second pause-subtraction algorithm.
const ACTIVE: [(u64, u64, u64); 4] = [
    (0, 120, 0),
    (125, 305, 120),
    (310, 590, 300),
    (595, 615, 580),
];
pub const VIDEO_NUM: [u64; 2] = [30_000, 60_000];
pub const AUDIO_RATE: [u32; 2] = [48_000, 44_100];
pub const SIZE: [[u32; 2]; 2] = [[64, 16], [40, 16]];
const AUDIO_GAPS: [(u64, u64); 2] = [(245, 246), (485, 487)];
const REC_GAPS: [(u64, u64); 2] = [(240, 241), (475, 477)];

pub fn writer(path: &Path) -> SessionMux {
    let video = [stream_title::SCREEN, stream_title::WEBCAM]
        .into_iter()
        .enumerate()
        .map(|(i, title)| VideoStream {
            settings: VideoSettings {
                encoder: "ffv1".into(),
                width: SIZE[i][0],
                height: SIZE[i][1],
                frame_rate: FrameRate::new(VIDEO_NUM[i] as u32, 1001),
                rate: RateControl::Quality(0),
                keyframe_interval: Some(60),
                preset: None,
            },
            input: InputFormat::Rgba,
            title: Some(title.into()),
        })
        .collect::<Vec<_>>();
    let audio = [stream_title::MICROPHONE, stream_title::SYSTEM_AUDIO]
        .into_iter()
        .enumerate()
        .map(|(i, title)| AudioStream {
            settings: AudioSettings {
                encoder: "pcm_f32le".into(),
                sample_rate: AUDIO_RATE[i],
                channels: 2,
                bitrate: None,
            },
            title: Some(title.into()),
        })
        .collect::<Vec<_>>();
    let writer = MediaWriter::create_recording(path, &video, &audio).unwrap();
    SessionMux::new(
        writer,
        VIDEO_NUM.map(|n| FrameRate::new(n as u32, 1001)).to_vec(),
        AUDIO_RATE.to_vec(),
    )
}

pub fn slots_count(role: usize) -> u64 {
    (REC_SECONDS * VIDEO_NUM[role]).div_ceil(1001)
}

pub fn sample_ns(role: usize, n: u64) -> u64 {
    ((2 * n + 1) * NS * 1001 / (2 * VIDEO_NUM[role])).min(REC_SECONDS * NS - 2)
}

pub fn slots(role: usize) -> impl Iterator<Item = u64> {
    (0..slots_count(role))
        .step_by(if role == 0 { 1 } else { 7 })
        .filter(move |&n| {
            let at = sample_ns(role, n);
            if role == 0 {
                !(400 * NS..401 * NS).contains(&at)
            } else {
                at < 590 * NS
            }
        })
}

pub fn wall_for_recording_ns(ns: u64) -> u64 {
    let &(wall_start, _, rec_start) = ACTIVE
        .iter()
        .rev()
        .find(|&&(_, _, start)| ns >= start * NS)
        .unwrap();
    wall_start * NS + (ns - rec_start * NS)
}

pub fn delivery_ns(role: usize, n: u64) -> u64 {
    wall_for_recording_ns(sample_ns(role, n)) + if role == 0 { 0 } else { 150_000_000 }
}

pub fn picture(id: u64, at: u64, width: u32, height: u32) -> Vec<u8> {
    let mut pixels = vec![0; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let lit = if y < 4 {
                at % (60 * NS) < NS / 10
            } else {
                (id >> (x / 2)) & 1 != 0
            };
            let luma = if lit { 255 } else { 0 };
            let offset = ((y * width + x) * 4) as usize;
            pixels[offset..offset + 4].copy_from_slice(&[luma, luma, luma, 255]);
        }
    }
    pixels
}

fn signal(role: usize, sample: u64) -> [f32; 2] {
    let rate = u64::from(AUDIO_RATE[role]);
    // Odd multiplication, rotation and XOR are a bijection on u32. Splitting
    // the word across stereo channels gives every sample frame a unique pair
    // throughout this workload, rather than a short repeating tone or hash.
    let index = u32::try_from(sample).expect("the 10-minute signal must not wrap");
    let code = index.wrapping_mul(0x9e37_79b1).rotate_left(13) ^ [0x1234_abcd, 0xa511_e9b3][role];
    let pulse = if sample % (60 * rate) < rate / 10 {
        0.5
    } else {
        0.0
    };
    [code & 0xffff, code >> 16].map(|word| {
        // Exact dyadics: ordinary samples are [0.125, 0.25); pulses are
        // [0.625, 0.75). Neither channel is zero outside deliberate gaps.
        0.125 + word as f32 / 524_288.0 + pulse
    })
}

pub fn expected_audio(role: usize, sample: u64) -> [f32; 2] {
    let (a, b) = REC_GAPS[role];
    let rate = u64::from(AUDIO_RATE[role]);
    if (a * rate..b * rate).contains(&sample) {
        [0.0; 2]
    } else {
        signal(role, sample)
    }
}

fn source_audio(role: usize, wall_sample: u64) -> [f32; 2] {
    let rate = u64::from(AUDIO_RATE[role]);
    match ACTIVE
        .iter()
        .find(|&&(a, b, _)| (a * rate..b * rate).contains(&wall_sample))
    {
        Some(&(a, _, rec)) => signal(role, wall_sample - a * rate + rec * rate),
        None => [0.875, -0.875], // Pause/post-stop data must never leak into output.
    }
}

fn capture_end(first: u64, count: u64, rate: u32) -> Duration {
    // Match AudioTimestamps::end: CPAL's first-sample instant and the block
    // duration are rounded separately. Rounding (first + count) / rate can
    // differ by a nanosecond and would test a different capture timestamp.
    Duration::from_secs_f64(first as f64 / f64::from(rate))
        + Duration::from_secs_f64(count as f64 / f64::from(rate))
}

pub struct AudioFeed {
    role: usize,
    first: u64,
    iteration: usize,
    done: bool,
    pub crossed_pauses: u8,
    pub crossed_stop: bool,
}

impl AudioFeed {
    pub fn new(role: usize) -> Self {
        Self {
            role,
            first: 0,
            iteration: 0,
            done: false,
            crossed_pauses: 0,
            crossed_stop: false,
        }
    }

    fn end(&self) -> u64 {
        const CHUNKS: [u64; 6] = [257, 960, 511, 2048, 127, 1536];
        let mut end = self.first + CHUNKS[self.iteration % CHUNKS.len()];
        let rate = u64::from(AUDIO_RATE[self.role]);
        let (start, stop) = AUDIO_GAPS[self.role];
        // Split only known drop boundaries. Pause and stop crossings remain intact.
        for boundary in [start * rate, stop * rate] {
            if self.first < boundary && end > boundary {
                end = boundary;
            }
        }
        end
    }

    pub fn delivery_ns(&self) -> u64 {
        if self.done {
            u64::MAX
        } else {
            let end = capture_end(self.first, self.end() - self.first, AUDIO_RATE[self.role]);
            u64::try_from(end.as_nanos()).unwrap() + [30_000_000, 70_000_000][self.role]
        }
    }

    pub fn deliver(&mut self, mux: &mut SessionMux, clock: &RecordingClock, origin: Instant) {
        let end = self.end();
        let rate = u64::from(AUDIO_RATE[self.role]);
        let count = end - self.first;
        assert!(
            count <= 2048,
            "source block size is independent of recording duration"
        );
        for (edge, boundary) in PAUSES
            .iter()
            .flat_map(|&(a, b)| [a * rate, b * rate])
            .enumerate()
        {
            if self.first < boundary && boundary < end {
                self.crossed_pauses |= 1 << edge;
            }
        }
        self.crossed_stop |= self.first < WALL_SECONDS * rate && end > WALL_SECONDS * rate;
        let (gap_start, gap_end) = AUDIO_GAPS[self.role];
        if !(gap_start * rate <= self.first && end <= gap_end * rate) {
            let samples = (self.first..end)
                .flat_map(|i| source_audio(self.role, i))
                .collect();
            let block = AudioBlock {
                samples,
                received: origin + capture_end(self.first, count, AUDIO_RATE[self.role]),
            };
            mux.captured_audio(self.role, clock, &block).unwrap();
        }
        self.first = end;
        self.iteration += 1;
        self.done = end >= WALL_SECONDS * rate;
    }
}

#[test]
fn callback_end_rounds_the_first_sample_and_block_duration_separately() {
    let received = capture_end(1217, 511, 44_100);
    assert_eq!(received.as_nanos(), 39_183_674);
    let rounded_absolute_end = Duration::from_secs_f64(1728.0 / 44_100.0);
    assert_eq!(rounded_absolute_end.as_nanos(), 39_183_673);
    assert_ne!(received, rounded_absolute_end);
}

#[test]
fn stereo_signal_encodes_full_sample_identity_without_a_short_period() {
    for role in 0..2 {
        let rate = u64::from(AUDIO_RATE[role]);
        for sample in [
            0,
            1,
            65535,
            65536,
            1 << 24,
            60 * rate,
            REC_SECONDS * rate - 1,
        ] {
            let pair = signal(role, sample);
            let pulse = sample % (60 * rate) < rate / 10;
            let offset = if pulse { 0.625 } else { 0.125 };
            let words = pair.map(|value| {
                assert!(value > 0.0 && value < 0.75);
                assert_eq!(value >= 0.5, pulse);
                let exact_word = (value - offset) * 524_288.0;
                assert_eq!(exact_word.fract(), 0.0);
                exact_word as u32
            });
            let code = words[0] | (words[1] << 16);
            // The odd multiplier's inverse independently recovers the original
            // index, including values beyond f32's consecutive-integer range.
            let decoded = (code ^ [0x1234_abcd, 0xa511_e9b3][role])
                .rotate_right(13)
                .wrapping_mul(0x0e8b_2f51);
            assert_eq!(u64::from(decoded), sample);
            assert_ne!(pair, signal(role, sample + 1));
        }
    }
}
