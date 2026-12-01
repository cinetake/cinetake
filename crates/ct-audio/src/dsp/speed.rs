//! Speed and pitch changes of a clip's audio: WSOLA ([`super::stretch`]) for the
//! tempo, a windowed-sinc resampler ([`super::resample`]) for the pitch.
//!
//! With `ρ = 2^(semitones / 12)` the target pitch factor is `P = ρ` when the pitch is
//! kept and `P = speed · ρ` without (like a tape). The stretch runs at tempo
//! `α = speed / P` and the resampler reads `P` frames per frame, so together they
//! play exactly `speed` input frames per output frame in both modes.
//!
//! The stretch's search costs grow with the square of the rate of the stream it runs
//! on, so it runs on the slower side of the resampler: a raised pitch is resampled
//! first (the stretch then makes one frame per output frame, not `P`), a lowered one
//! last.

use ct_model::Speed;
use ct_model::timeline::MAX_PITCH;

use super::resample::SincResampler;
use super::stretch::Wsola;

/// Speed and pitch of a clip's audio, normalized so that settings that sound the same
/// compare equal (the pitch is clamped to ±12 semitones, and keeping the pitch makes
/// no difference at normal speed).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShiftParams {
    speed: Speed,
    semitones: f32,
    keep_pitch: bool,
}

/// Tempos and ratios this close to 1 are 1: that stage is left out, and the other one
/// plays the whole speed (so the timing stays exact).
const UNITY: f64 = 1e-9;

impl ShiftParams {
    pub fn new(speed: Speed, semitones: f32, keep_pitch: bool) -> Self {
        let semitones = if semitones.is_nan() {
            0.0
        } else {
            semitones.clamp(-MAX_PITCH, MAX_PITCH)
        };
        Self {
            speed,
            semitones,
            keep_pitch: keep_pitch || speed.is_normal(),
        }
    }

    pub fn speed(&self) -> Speed {
        self.speed
    }

    pub fn semitones(&self) -> f32 {
        self.semitones
    }

    pub fn keep_pitch(&self) -> bool {
        self.keep_pitch
    }

    /// Whether the output equals the input (normal speed, no pitch change).
    pub fn is_identity(&self) -> bool {
        self.speed.is_normal() && self.semitones == 0.0
    }

    /// Input frames per intermediate frame of the time stretch (`α`; 1: none).
    pub fn tempo(&self) -> f64 {
        self.stages().0
    }

    /// Intermediate frames per output frame of the resampler (`P`; 1: none).
    pub fn ratio(&self) -> f64 {
        self.stages().1
    }

    /// Tempo of the stretch and ratio of the resampler.
    fn stages(&self) -> (f64, f64) {
        let speed = self.speed.factor();
        let pitch = (self.semitones as f64 / 12.0).exp2();
        let ratio = if self.keep_pitch {
            pitch
        } else {
            speed * pitch
        };
        let tempo = speed / ratio;
        if (tempo - 1.0).abs() < UNITY {
            (1.0, speed)
        } else if (ratio - 1.0).abs() < UNITY {
            (speed, 1.0)
        } else {
            (tempo, ratio)
        }
    }
}

/// Input frames of a stream that are requested in order from a reader: the frames
/// `[lo, hi)` of `bounds`. Frames outside them read as silence and are never
/// requested, and none are requested twice.
pub(crate) struct Input {
    bounds: (i64, i64),
    /// Index of the first buffered frame.
    start: i64,
    frames: Vec<f32>,
}

impl Input {
    /// An empty buffer whose first frame will be `start`.
    pub(crate) fn new(bounds: (i64, i64), start: i64) -> Self {
        Self {
            bounds,
            start,
            frames: Vec::new(),
        }
    }

    /// Index of the first buffered frame.
    pub(crate) fn buffered_from(&self) -> i64 {
        self.start
    }

    /// First frame asked of the reader.
    pub(crate) fn first_read(&self) -> i64 {
        self.start
            .clamp(self.bounds.0, self.bounds.1.max(self.bounds.0))
    }

    /// Index after the last buffered frame.
    pub(crate) fn end(&self) -> i64 {
        self.start + (self.frames.len() / 2) as i64
    }

    /// Buffers the frames before `until`.
    pub(crate) fn need(&mut self, until: i64, read: &mut dyn FnMut(&mut [f32])) {
        let end = self.end();
        if until <= end {
            return;
        }
        self.frames
            .resize(self.frames.len() + (until - end) as usize * 2, 0.0);
        let (from, to) = (end.max(self.bounds.0), until.min(self.bounds.1));
        if from < to {
            let at = |i: i64| (i - self.start) as usize * 2;
            let (a, b) = (at(from), at(to));
            read(&mut self.frames[a..b]);
        }
    }

    /// The buffered frames `[from, from + count)` (interleaved stereo).
    pub(crate) fn slice(&self, from: i64, count: usize) -> &[f32] {
        let at = (from - self.start) as usize * 2;
        &self.frames[at..at + count * 2]
    }

    /// Forgets the frames before `index` (never more than is buffered: the reader
    /// continues where it is).
    pub(crate) fn release_before(&mut self, index: i64) {
        let drop = (index.min(self.end()) - self.start).max(0) as usize;
        if drop > 0 {
            self.frames.drain(..drop * 2);
            self.start += drop as i64;
        }
    }
}

/// The input read at `ratio` frames per frame (higher and faster, like a tape): frame
/// `j` is the input at position `anchor + j · ratio`. With the pitch raised, the
/// stretch reads this stream rather than the input, so that it never runs on a stream
/// faster than the output.
struct Pitched {
    resampler: SincResampler,
    input: Input,
    anchor: (i64, f64),
    /// Next frame it delivers.
    next: i64,
    /// Scratch buffer: the read positions of one call.
    positions: Vec<(i64, f64)>,
}

impl Pitched {
    /// The stream from frame `first` on, reading the input frames within `bounds`.
    fn new(resampler: SincResampler, anchor: (i64, f64), bounds: (i64, i64), first: i64) -> Self {
        let mut pitched = Self {
            resampler,
            input: Input::new(bounds, 0),
            anchor,
            next: first,
            positions: Vec::new(),
        };
        let reach = pitched.resampler.reach() as i64;
        pitched.input = Input::new(bounds, pitched.position(first).0 - reach + 1);
        pitched
    }

    /// The frames `[lo, hi)` of the stream whose positions lie within the input
    /// frames `bounds`.
    fn frames_within(bounds: (i64, i64), anchor: (i64, f64), ratio: f64) -> (i64, i64) {
        let at = |i: i64| ((i - anchor.0) as f64 - anchor.1) / ratio;
        (at(bounds.0).ceil() as i64, at(bounds.1).ceil() as i64)
    }

    /// Input position of frame `j` (computed from `j`, so it never drifts).
    fn position(&self, j: i64) -> (i64, f64) {
        let x = self.anchor.1 + j as f64 * self.resampler.ratio();
        let whole = x.floor();
        (self.anchor.0 + whole as i64, x - whole)
    }

    /// The next `out.len() / 2` frames; `read` delivers the next input frames.
    fn read(&mut self, out: &mut [f32], read: &mut dyn FnMut(&mut [f32])) {
        let frames = (out.len() / 2) as i64;
        let mut positions = std::mem::take(&mut self.positions);
        positions.clear();
        positions.extend((self.next..=self.next + frames).map(|j| self.position(j)));
        let reach = self.resampler.reach() as i64;
        let taps = 2 * self.resampler.reach();
        let (last, _) = positions[positions.len() - 2];
        let (after, _) = positions[positions.len() - 1];
        self.input.need(last + reach + 1, read);
        for (frame, (i, frac)) in out.as_chunks_mut::<2>().0.iter_mut().zip(&positions) {
            *frame = self
                .resampler
                .interpolate(self.input.slice(i - reach + 1, taps), *frac);
        }
        self.input.release_before(after - reach + 1);
        self.positions = positions;
        self.next += frames;
    }
}

/// How the time stretch and the resampler are arranged. The stretch's search costs
/// grow with the square of the rate of the stream it runs on, so it always runs on
/// the slower side of the resampler.
enum Stages {
    /// The stretch alone plays the speed.
    Stretch(Wsola),
    /// The resampler alone plays the speed (tape mode without a pitch change).
    Tape {
        resampler: SincResampler,
        input: Input,
    },
    /// Pitch lowered (`P < 1`): the resampler reads the stretch's output, fewer frames
    /// than it delivers.
    StretchFirst {
        stretch: Wsola,
        resampler: SincResampler,
    },
    /// Pitch raised (`P > 1`): the stretch reads the resampled input, one frame per
    /// output frame (instead of `P`).
    ResampleFirst { pitched: Pitched, stretch: Wsola },
}

/// A clip's audio at another speed or pitch, addressed by output frame (frame 0 is the
/// clip's first sample).
pub struct SpeedShift {
    params: ShiftParams,
    tempo: f64,
    ratio: f64,
    /// Input position (index, fraction) that output frame 0 plays.
    anchor: (i64, f64),
    stages: Stages,
    /// Next output frame.
    next: i64,
    /// Scratch buffer: the resampler's read positions of one call.
    positions: Vec<(i64, f64)>,
}

impl SpeedShift {
    /// `None` when the output equals the input (and for stills, which have no sound).
    /// `anchor` is the input position (index and fraction) that output frame 0 plays,
    /// `bounds` the input frames the clip may read (`[lo, hi)`), and `start` the first
    /// output frame to deliver.
    pub fn new(
        rate: u32,
        params: ShiftParams,
        anchor: (i64, f64),
        bounds: (i64, i64),
        start: i64,
    ) -> Option<Self> {
        if params.is_identity() || params.speed.is_still() {
            return None;
        }
        let (tempo, ratio) = params.stages();
        let flat_anchor = anchor.0 as f64 + anchor.1;
        let stages = if ratio == 1.0 {
            Stages::Stretch(Wsola::new(rate, tempo, flat_anchor, bounds, start))
        } else if tempo == 1.0 {
            let resampler = SincResampler::new(ratio);
            let (i, _) = tape_position(anchor, params.speed, start);
            let input = Input::new(bounds, i - resampler.reach() as i64 + 1);
            Stages::Tape { resampler, input }
        } else if ratio < 1.0 {
            // The resampler reads the stretch's output around frame `m · ratio`.
            let resampler = SincResampler::new(ratio);
            let first = stretch_position(ratio, start).0 - resampler.reach() as i64 + 1;
            let stretch = Wsola::new(rate, tempo, flat_anchor, bounds, first);
            Stages::StretchFirst { stretch, resampler }
        } else {
            // The stretch's frame 0 is the resampled input at the anchor.
            let within = Pitched::frames_within(bounds, anchor, ratio);
            let stretch = Wsola::new(rate, tempo, 0.0, within, start);
            let pitched = Pitched::new(
                SincResampler::new(ratio),
                anchor,
                bounds,
                stretch.first_input(),
            );
            Stages::ResampleFirst { pitched, stretch }
        };
        Some(Self {
            params,
            tempo,
            ratio,
            anchor,
            stages,
            next: start,
            positions: Vec::new(),
        })
    }

    pub fn params(&self) -> ShiftParams {
        self.params
    }

    /// First input frame it reads (where the caller opens its reader).
    pub fn first_input(&self) -> i64 {
        match &self.stages {
            Stages::Stretch(stretch) | Stages::StretchFirst { stretch, .. } => {
                stretch.first_input()
            }
            Stages::Tape { input, .. } => input.first_read(),
            Stages::ResampleFirst { pitched, .. } => pitched.input.first_read(),
        }
    }

    /// The next `out.len() / 2` output frames (interleaved stereo); `input` delivers the
    /// next input frames, contiguous from [`Self::first_input`] on.
    pub fn process(&mut self, out: &mut [f32], input: &mut dyn FnMut(&mut [f32])) {
        let frames = (out.len() / 2) as i64;
        if frames == 0 {
            return;
        }
        let (start, end) = (self.next, self.next + frames);
        self.next = end;
        let (anchor, speed, ratio) = (self.anchor, self.params.speed, self.ratio);
        // Where each output frame (and the one after them) reads.
        let mut positions = std::mem::take(&mut self.positions);
        positions.clear();
        let (resampler, source): (&SincResampler, &mut dyn Source) = match &mut self.stages {
            Stages::Stretch(stretch) => return stretch.process(out, input),
            Stages::ResampleFirst { pitched, stretch } => {
                return stretch.process(out, &mut |frames| pitched.read(frames, input));
            }
            Stages::Tape { resampler, input } => {
                positions.extend((start..=end).map(|m| tape_position(anchor, speed, m)));
                (resampler, input)
            }
            Stages::StretchFirst { stretch, resampler } => {
                positions.extend((start..=end).map(|m| stretch_position(ratio, m)));
                (resampler, stretch)
            }
        };
        let reach = resampler.reach() as i64;
        let taps = 2 * resampler.reach();
        let (last, _) = positions[positions.len() - 2];
        let (after, _) = positions[positions.len() - 1];
        source.need(last + reach + 1, input);
        for (frame, (i, frac)) in out.as_chunks_mut::<2>().0.iter_mut().zip(&positions) {
            *frame = resampler.interpolate(source.frames(i - reach + 1, taps), *frac);
        }
        source.release_before(after - reach + 1);
        self.positions = positions;
    }

    /// First output frame from which on everything depends only on input frames at or
    /// after `source` (conservative: it may be later than necessary).
    pub fn output_after_input(&self, source: i64) -> i64 {
        let anchor = self.anchor.0 as f64 + self.anchor.1;
        // Input frames before an output frame's nominal position that it may read.
        let reach = match &self.stages {
            Stages::Stretch(stretch) => stretch.reach(),
            Stages::Tape { resampler, .. } => resampler.reach() as f64 + 1.0,
            Stages::StretchFirst { stretch, resampler } => {
                stretch.reach() + (resampler.reach() as f64 + 1.0) * self.tempo
            }
            Stages::ResampleFirst { pitched, stretch } => {
                pitched.resampler.reach() as f64 + 1.0 + stretch.reach() * self.ratio
            }
        };
        let m = ((source as f64 + reach - anchor) / self.params.speed.factor()).ceil();
        m.max(0.0) as i64
    }

    /// Frames the time stretch has made so far, if it runs.
    #[cfg(test)]
    fn stretched(&self) -> Option<i64> {
        match &self.stages {
            Stages::Stretch(stretch)
            | Stages::StretchFirst { stretch, .. }
            | Stages::ResampleFirst { stretch, .. } => Some(stretch.produced()),
            Stages::Tape { .. } => None,
        }
    }
}

/// Input position of output frame `m` in tape mode: exactly `anchor + m · speed` (the
/// speed is a whole number of millionths).
fn tape_position(anchor: (i64, f64), speed: Speed, m: i64) -> (i64, f64) {
    const PPM: i128 = 1_000_000;
    let q = m as i128 * speed.ppm() as i128;
    let index = anchor.0 + q.div_euclid(PPM) as i64;
    let frac = anchor.1 + q.rem_euclid(PPM) as f64 / PPM as f64;
    if frac >= 1.0 {
        (index + 1, frac - 1.0)
    } else {
        (index, frac)
    }
}

/// Position of output frame `m` in the stretch's output, which the resampler reads at
/// `ratio` frames per frame.
fn stretch_position(ratio: f64, m: i64) -> (i64, f64) {
    let x = m as f64 * ratio;
    let index = x.floor();
    (index as i64, x - index)
}

/// A stream the resampler reads at the end: the input itself (tape mode) or the
/// stretch's output.
trait Source {
    /// Makes the frames before `until` available.
    fn need(&mut self, until: i64, read: &mut dyn FnMut(&mut [f32]));
    /// The frames `[from, from + count)` (interleaved stereo).
    fn frames(&self, from: i64, count: usize) -> &[f32];
    /// Forgets the frames before `index`.
    fn release_before(&mut self, index: i64);
}

impl Source for Input {
    fn need(&mut self, until: i64, read: &mut dyn FnMut(&mut [f32])) {
        Input::need(self, until, read);
    }

    fn frames(&self, from: i64, count: usize) -> &[f32] {
        self.slice(from, count)
    }

    fn release_before(&mut self, index: i64) {
        Input::release_before(self, index);
    }
}

impl Source for Wsola {
    fn need(&mut self, until: i64, read: &mut dyn FnMut(&mut [f32])) {
        self.produce(until, read);
    }

    fn frames(&self, from: i64, count: usize) -> &[f32] {
        Wsola::frames(self, from, count)
    }

    fn release_before(&mut self, index: i64) {
        Wsola::release_before(self, index);
    }
}

#[cfg(test)]
mod tests {
    use super::super::stretch::grain_size;
    use super::*;

    const RATE: u32 = 48_000;

    fn params(speed: f64, semitones: f32, keep_pitch: bool) -> ShiftParams {
        ShiftParams::new(Speed::from_factor(speed), semitones, keep_pitch)
    }

    /// An interleaved stereo sine at amplitude 0.5 (left) and 0.25 (right). (The
    /// stretch aligns its grains on the mono sum: channels in opposite phase would
    /// cancel there.)
    fn tone(frequency: f64, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let s = (0.5 * (std::f64::consts::TAU * frequency * i as f64 / RATE as f64).sin())
                    as f32;
                [s, 0.5 * s]
            })
            .collect()
    }

    /// Output frames `start..start + frames` of `input` shifted by `p` (anchor at
    /// `anchor`, bounds the whole input), pulled `pull` frames at a time; the reader
    /// panics when asked for a frame outside `bounds`.
    fn shifted(
        input: &[f32],
        p: ShiftParams,
        anchor: (i64, f64),
        bounds: (i64, i64),
        start: i64,
        frames: usize,
        pull: usize,
    ) -> Vec<f32> {
        let mut shift = SpeedShift::new(RATE, p, anchor, bounds, start).unwrap();
        let mut next = shift.first_input();
        assert!(next >= bounds.0);
        let mut read = |out: &mut [f32]| {
            let count = (out.len() / 2) as i64;
            assert!(
                next >= bounds.0 && next + count <= bounds.1,
                "read {next}..{} outside {bounds:?}",
                next + count
            );
            out.copy_from_slice(&input[next as usize * 2..(next + count) as usize * 2]);
            next += count;
        };
        let mut out = vec![0.0f32; frames * 2];
        for chunk in out.chunks_mut(pull * 2) {
            shift.process(chunk, &mut read);
        }
        out
    }

    fn frequency(samples: &[f32]) -> f64 {
        let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
        let crossings: Vec<f64> = left
            .windows(2)
            .enumerate()
            .filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0)
            .map(|(i, w)| i as f64 + (-w[0] / (w[1] - w[0])) as f64)
            .collect();
        let (first, last) = (crossings[0], crossings[crossings.len() - 1]);
        (crossings.len() - 1) as f64 * RATE as f64 / (last - first)
    }

    #[test]
    fn settings_that_sound_alike_are_equal() {
        assert!(params(1.0, 0.0, true).is_identity());
        assert!(params(1.0, 0.0, false).is_identity());
        assert_eq!(params(1.0, 0.0, false), params(1.0, 0.0, true));
        assert_eq!(params(1.0, 3.0, false), params(1.0, 3.0, true));
        assert_ne!(params(2.0, 0.0, false), params(2.0, 0.0, true));
        assert_eq!(params(1.0, 30.0, true), params(1.0, 12.0, true));
        assert_eq!(params(1.0, f32::NAN, true), params(1.0, 0.0, true));
        assert!(!params(1.0, 0.5, true).is_identity());
        assert!(SpeedShift::new(RATE, params(1.0, 0.0, false), (0, 0.0), (0, 10), 0).is_none());
    }

    #[test]
    fn tempo_and_ratio_multiply_to_the_speed() {
        let cases = [
            // speed, semitones, keep pitch, tempo, ratio
            (2.0, 0.0, true, 2.0, 1.0),
            (2.0, 0.0, false, 1.0, 2.0),
            (0.5, 0.0, false, 1.0, 0.5),
            (1.0, 12.0, true, 0.5, 2.0),
            (1.0, -12.0, false, 2.0, 0.5),
            (2.0, 12.0, true, 1.0, 2.0),
            (2.0, 12.0, false, 0.5, 4.0),
            (0.25, 0.0, true, 0.25, 1.0),
        ];
        for (speed, semitones, keep, tempo, ratio) in cases {
            let p = params(speed, semitones, keep);
            assert!(
                (p.tempo() - tempo).abs() < 1e-12,
                "{p:?}: tempo {}",
                p.tempo()
            );
            assert!(
                (p.ratio() - ratio).abs() < 1e-12,
                "{p:?}: ratio {}",
                p.ratio()
            );
        }
        let p = params(1.3, 7.0, true);
        assert!((p.tempo() * p.ratio() - 1.3).abs() < 1e-12);
    }

    #[test]
    fn tape_mode_reads_exact_positions() {
        // Impulses every 1000 input frames at 2.5×, tape mode: output frame m reads
        // input 7 + m · 2.5, so impulse k peaks at output (1000 k − 7) / 2.5.
        let mut input = vec![0.0f32; 20_000 * 2];
        for k in 1..19 {
            input[k * 2_000] = 1.0;
            input[k * 2_000 + 1] = 1.0;
        }
        let out = shifted(
            &input,
            params(2.5, 0.0, false),
            (7, 0.0),
            (0, 20_000),
            0,
            7_000,
            480,
        );
        for k in 2..17 {
            let expected = (1_000.0 * k as f64 - 7.0) / 2.5;
            let around = expected.floor() as usize - 20..expected.floor() as usize + 20;
            let (sum, weighted) = around.fold((0.0, 0.0), |(s, w), m| {
                (s + out[m * 2] as f64, w + out[m * 2] as f64 * m as f64)
            });
            let centre = weighted / sum;
            assert!(
                (centre - expected).abs() < 0.02,
                "impulse {k} at {centre}, not {expected}"
            );
        }
    }

    #[test]
    fn output_does_not_depend_on_the_pull_size() {
        let input = tone(440.0, 6 * RATE as usize);
        for p in [
            params(0.5, 0.0, true),
            params(1.5, 0.0, false),
            params(1.0, 5.0, true),
            params(3.0, -4.0, false),
        ] {
            let frames = (4.0 * RATE as f64 / p.speed().factor()).min(150_000.0) as usize;
            for start in [0, 30_017] {
                let reference = shifted(
                    &input,
                    p,
                    (1_000, 0.25),
                    (1_000, 260_000),
                    start,
                    frames,
                    480,
                );
                for pull in [1, 4_096] {
                    let other = shifted(
                        &input,
                        p,
                        (1_000, 0.25),
                        (1_000, 260_000),
                        start,
                        frames,
                        pull,
                    );
                    assert!(other == reference, "{p:?} from {start} in pulls of {pull}");
                }
            }
        }
    }

    #[test]
    fn reads_stay_inside_the_bounds() {
        let input = tone(440.0, 4 * RATE as usize);
        let bounds = (48_000, 96_000);
        for p in [
            params(0.1, 0.0, true),
            params(10.0, 0.0, true),
            params(10.0, 0.0, false),
            params(0.1, 0.0, false),
            params(1.0, -12.0, true),
            params(4.0, 12.0, false),
        ] {
            let length = (48_000.0 / p.speed().factor()) as i64;
            for start in [0, length / 3] {
                // `shifted` panics on a read outside the bounds.
                let out = shifted(
                    &input,
                    p,
                    (48_000, 0.0),
                    bounds,
                    start,
                    (length - start) as usize,
                    4_096,
                );
                assert!(out.iter().any(|s| s.abs() > 0.1), "{p:?} from {start}");
            }
        }
    }

    #[test]
    fn pitch_changes_the_frequency_but_not_the_length() {
        let input = tone(440.0, 4 * RATE as usize);
        for (p, expected) in [
            (params(1.0, 12.0, true), 880.0),
            (params(1.0, -12.0, true), 220.0),
            (params(1.0, 7.0, true), 440.0 * 2f64.powf(7.0 / 12.0)),
            (params(2.0, 0.0, false), 880.0),
            (params(0.5, 0.0, false), 220.0),
            (params(2.0, 0.0, true), 440.0),
            (params(2.0, 12.0, true), 880.0),
        ] {
            let frames = (2.0 * RATE as f64 / p.speed().factor()) as usize;
            let out = shifted(&input, p, (0, 0.0), (0, 4 * RATE as i64), 0, frames, 480);
            let f = frequency(&out[9_600..]);
            assert!(
                (f / expected - 1.0).abs() < 0.01,
                "{p:?}: {f} Hz, not {expected}"
            );
        }
    }

    #[test]
    fn the_stretch_never_runs_faster_than_the_output() {
        // The stretch's search costs grow with the square of its stream's rate. With
        // the pitch raised it runs on the resampled stream, one frame per output frame,
        // never on a stream oversampled by the pitch factor (20 frames per output frame
        // at 10× with +12 semitones, tape-like). Lowered, the resampler reads fewer
        // stretched frames than it delivers.
        let input = tone(440.0, 8 * RATE as usize);
        for p in [
            params(10.0, 12.0, false),
            params(4.0, 7.0, false),
            params(1.0, 5.0, true),
            params(0.5, 12.0, true),
            params(2.0, -12.0, true),
            params(2.0, 0.0, true),
        ] {
            let frames = RATE as i64 / 2;
            let bounds = (0, 8 * RATE as i64);
            let mut shift = SpeedShift::new(RATE, p, (0, 0.0), bounds, 0).unwrap();
            let mut next = shift.first_input();
            let mut read = |out: &mut [f32]| {
                let count = out.len() / 2;
                out.copy_from_slice(&input[next as usize * 2..(next as usize + count) * 2]);
                next += count as i64;
            };
            let mut out = vec![0.0f32; 480 * 2];
            for _ in 0..frames / 480 {
                shift.process(&mut out, &mut read);
            }
            let stretched = shift.stretched().expect("a stretch runs");
            // Up to two grains of look-ahead.
            let grain = grain_size(p.tempo(), RATE).0 as i64;
            assert!(
                stretched <= frames + 2 * grain,
                "{p:?}: {stretched} stretched frames for {frames} output frames"
            );
        }
    }

    #[test]
    #[ignore = "bench: run in release"]
    fn bench_fast_tape_mode_with_a_raised_pitch() {
        // The costliest voice: 10× like a tape and +12 semitones (`P` = 20), at the
        // device rates the mixer may run at. With the stretch on the 20× oversampled
        // stream (before the resampler) it took 57 % of a core at 192 kHz, 16 % at
        // 96 kHz and 5 % at 48 kHz.
        let p = params(10.0, 12.0, false);
        for rate in [48_000, 96_000, 192_000] {
            let seconds = 3.0;
            let mut shift = SpeedShift::new(rate, p, (0, 0.0), (0, i64::MAX / 4), 0).unwrap();
            let mut next = shift.first_input();
            let mut read = |out: &mut [f32]| {
                for frame in out.as_chunks_mut::<2>().0 {
                    let s = (0.3 * (next as f64 * 0.0573).sin()) as f32;
                    *frame = [s, 0.7 * s];
                    next += 1;
                }
            };
            let chunk = (rate / 100) as usize;
            let mut out = vec![0.0f32; chunk * 2];
            let started = std::time::Instant::now();
            for _ in 0..(seconds * 100.0) as usize {
                shift.process(&mut out, &mut read);
            }
            let cost = started.elapsed().as_secs_f64() / seconds;
            eprintln!("{rate} Hz: {:.2} % of a core", cost * 100.0);
            assert!(cost < 0.25, "{rate} Hz: {:.1} % of a core", cost * 100.0);
        }
    }

    #[test]
    fn output_after_input_is_conservative() {
        // Whatever the mode, no output frame from `output_after_input(s)` on contains
        // anything of the input before `s` (which is poisoned with NaN here).
        let input = tone(440.0, 4 * RATE as usize);
        for p in [
            params(0.5, 0.0, true),
            params(4.0, 0.0, false),
            params(1.0, 7.0, true),
            params(3.0, 5.0, false),
            params(10.0, 0.0, true),
        ] {
            let source = 60_000;
            let mut poisoned = input.clone();
            poisoned[..source * 2].fill(f32::NAN);
            let frames = (3.0 * RATE as f64 / p.speed().factor()) as usize;
            let bounds = (0, 4 * RATE as i64);
            let out = shifted(&poisoned, p, (0, 0.0), bounds, 0, frames, 480);
            let shift = SpeedShift::new(RATE, p, (0, 0.0), bounds, 0).unwrap();
            let from = shift.output_after_input(source as i64) as usize;
            assert!(from < frames, "{p:?}: {from}");
            assert!(out[from * 2..].iter().all(|s| s.is_finite()), "{p:?}");
            // ... and it is not much later than the nominal position.
            let nominal = source as f64 / p.speed().factor();
            assert!(
                (from as f64) < nominal + 0.25 * RATE as f64,
                "{p:?}: {from} vs {nominal}"
            );
        }
    }
}
