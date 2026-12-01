//! A clip's voice on the timeline: its audio after the effects ([`ClipVoice`], in
//! media time), played at the clip's speed and pitch and addressed by timeline sample.
//!
//! At normal speed without a pitch change, timeline sample `n` plays source sample
//! `n + offset`, exactly as before speeds existed. Otherwise a [`SpeedShift`] retimes
//! the voice. Its grid is anchored at the clip's first sample, and the source position
//! of that sample is computed exactly from the clip's mapping
//! ([`ct_model::Clip::source_time`] without rounding), so the audio stays in sync with
//! the pictures and never drifts. A voice opened at a given sample always renders the
//! same: playback that starts a clip at its first sample plays exactly what an export
//! renders.
//!
//! Where clips meet on a track ([`layout`]):
//! - A retimed clip that continues its left neighbour (the parts of a split clip: the
//!   same media, speed and pitch, the neighbour's media range running on into its own)
//!   with the same effects is timed as one clip with it, and it takes over the
//!   neighbour's voice at the cut, so it sounds exactly like the clip it was cut from.
//!   Only effects without a gain of their own are handed over like that: every part is
//!   leveled or normalized on its own media range, and the stretch has read ahead of the
//!   cut, so a gain or setting changed there would come late.
//! - Where a retimed clip meets a neighbour whose media plays on exactly in its own
//!   (other speeds after Speed of Range, or the parts of a split clip with another pitch
//!   or other effects), the two cross over within [`JOINT_FADE_MS`] on each side of the
//!   cut, each reading on into the other's media for that, instead of cutting hard:
//!   there is no click. What a voice reads of the other's media has the other's gain of
//!   leveling or normalization ([`Edges`]), so neither is heard at the other's level.
//!   (A grid sounding before its clip's first sample starts a little earlier, so that
//!   it plays there as inside a clip.)
//! - Where the neighbour's media starts only about where the clip's stops, by up to
//!   what fitting a length to the frame grid moves (the parts of a split clip retimed one
//!   by one), the two fade out and in within [`JOINT_FADE_MS`] on their own side of the
//!   cut. At a high speed that much media can also be a few frames cut out, so neither
//!   reads beyond its range there.
//! - Clips continuing each other cross over and fade as one: a part shorter than the
//!   crossover leaves the rest of it to the part after (or before) it.
//! - Any other neighbours (other recordings, or a longer stretch cut out between two
//!   parts of one) meet with a hard cut, as at normal speed.
//!
//! So nothing beyond a clip's media range is heard, not even what was trimmed off right
//! at the cut, unless the neighbour plays it there itself.
//!
//! A change of pitch while playing keeps the voice's reader and effects: only the
//! retiming stage is replaced where the voice is, gliding over from the old one within
//! [`STAGE_FADE_MS`]. The voice keeps the source frames it delivered lately, so the new
//! stage can start a little before where the reader is.

use std::collections::VecDeque;
use std::path::Path;

use ct_audio::dsp::stretch::grain_size;
use ct_audio::dsp::{EffectChain, ShiftParams, SpeedShift};
use ct_model::time::TICKS_PER_SECOND;
use ct_model::{Clip, ClipId, ClipSource, Time};

use crate::audio_analysis::AnalysisKey;
use crate::mixer::interrupt::RenderControl;
use crate::mixer::{ClipVoice, MAX_SKIP_SECONDS, first_sample_from, nearest_sample};

/// Millionths per unit speed.
const PPM: i128 = 1_000_000;
/// Half the crossover where a retimed clip meets a neighbour it does not continue (and
/// the length of a fade on either side of a cut).
pub(crate) const JOINT_FADE_MS: f64 = 2.5;
/// Length of the glide from one pitch to the next while playing.
const STAGE_FADE_MS: f64 = 10.0;

/// What a voice plays from its source frames: how its timeline samples map to them
/// (its speed, pitch and anchor) and which of them it may read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Timing {
    params: ShiftParams,
    /// Source sample = timeline sample + `offset` when nothing is retimed.
    offset: i64,
    /// Timeline sample of the retimed output's frame 0 (the first sample of the clip,
    /// or of the clip it continues), and the source position (index and fraction) it
    /// plays.
    first: i64,
    anchor: (i64, f64),
    /// The source frames a retimed voice may read (`[lo, hi)`).
    bounds: (i64, i64),
}

/// How a clip's audio lies on the timeline next to its neighbours.
pub(crate) struct Layout {
    pub(crate) timing: Timing,
    /// The timeline samples it sounds at (`[from, to)`): its own, and those where it
    /// crosses over with a neighbour.
    pub(crate) sounds: (i64, i64),
    /// The timeline samples (`[from, to)`) over which its share of the sound rises from
    /// nothing at its start (crossing over from its left neighbour, or fading in), and
    /// over which it falls to nothing at its end.
    fade_in: Option<(i64, i64)>,
    fade_out: Option<(i64, i64)>,
    /// The left neighbour it continues: its voice goes on in this clip.
    pub(crate) continues: Option<ClipId>,
    /// The source frames of its own media (of all the clips it is timed with), and the
    /// neighbours whose media it plays before and after them while crossing over.
    pub(crate) own: (i64, i64),
    pub(crate) beyond: (Option<ClipId>, Option<ClipId>),
}

impl Layout {
    /// Whether it crosses over with a neighbour or fades anywhere in `[from, to)`.
    pub(crate) fn fades_within(&self, from: i64, to: i64) -> bool {
        [self.fade_in, self.fade_out]
            .into_iter()
            .flatten()
            .any(|(a, b)| a < to && from < b)
    }

    /// Its share of the sound at timeline sample `n` where it crosses over with a
    /// neighbour or fades (1 elsewhere). The two shares of a crossover add up to one.
    pub(crate) fn share(&self, n: i64) -> f32 {
        let rising = |(from, to): (i64, i64)| {
            let x = ((n - from) as f64 + 0.5) / (to - from).max(1) as f64;
            (0.5 - 0.5 * (std::f64::consts::PI * x.clamp(0.0, 1.0)).cos()) as f32
        };
        let mut share = 1.0;
        if let Some(window) = self.fade_in {
            share *= rising(window);
        }
        if let Some(window) = self.fade_out {
            share *= 1.0 - rising(window);
        }
        share
    }
}

/// How a voice weighs the source frames it reads of its neighbours' media while it
/// crosses over with them: those before `lo` by `before`, those from `hi` on by
/// `after`. A neighbour leveled or normalized on its own media range plays at another
/// gain: the voice's own chain runs that media too, so its gain is set right here
/// (the frames read at the edge then carry the gain of the clip they belong to, as at
/// a hard cut).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Edges {
    pub(crate) lo: i64,
    pub(crate) before: f32,
    pub(crate) hi: i64,
    pub(crate) after: f32,
}

impl Edges {
    /// Every frame as it comes.
    const NONE: Edges = Edges {
        lo: i64::MIN,
        before: 1.0,
        hi: i64::MAX,
        after: 1.0,
    };

    /// Weighs `frames` (interleaved stereo, the first one source frame `from`).
    fn apply(&self, from: i64, frames: &mut [f32]) {
        let count = (frames.len() / 2) as i64;
        if self.before != 1.0 && from < self.lo {
            let n = (self.lo - from).min(count) as usize;
            frames[..n * 2].iter_mut().for_each(|s| *s *= self.before);
        }
        if self.after != 1.0 && from + count > self.hi {
            let skip = (self.hi - from).max(0) as usize;
            frames[skip * 2..].iter_mut().for_each(|s| *s *= self.after);
        }
    }
}

/// How two clips on a track meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Joint {
    /// They do not touch, or one of them has no sound.
    Apart,
    /// The left one ends where the right one starts: a cut.
    Cut,
    /// The right one is retimed like the left one and plays on where the left one
    /// stops: the two sound like one clip.
    Continues,
    /// At least one of them is retimed, and the right one's media plays on exactly where
    /// the left one's stops: they cross over around the cut.
    CrossOver,
    /// At least one of them is retimed, and the right one's media starts about where the
    /// left one's stops, but not exactly: each fades within its own range.
    Fades,
}

/// The audio stream a clip plays.
fn audio_source(clip: &Clip) -> Option<(ct_model::MediaId, usize)> {
    match clip.source {
        ClipSource::Media {
            media,
            audio_stream: Some(stream),
            ..
        } => Some((media, stream)),
        _ => None,
    }
}

/// Whether the clip makes a sound at all (stills show a frame and are silent).
fn sounds(clip: &Clip) -> bool {
    clip.source.has_audio() && !clip.is_still()
}

/// How `left` and `right` meet, on a project whose frames are `frame` long.
fn joint(left: &Clip, right: &Clip, frame: Time) -> Joint {
    if left.end() != right.start || !sounds(left) || !sounds(right) {
        return Joint::Apart;
    }
    let p = params(left);
    if p.is_identity() && params(right).is_identity() {
        // Sample-exact as it is.
        return Joint::Cut;
    }
    let same_source = match (&left.source, &right.source) {
        (ClipSource::Group(a), ClipSource::Group(b)) => a == b,
        _ => audio_source(left).is_some() && audio_source(left) == audio_source(right),
    };
    if !same_source {
        return Joint::Cut;
    }
    let gap = (left.source_out() - right.source_in).abs();
    if gap == Time::ZERO && params(right) == p && one_chain(left, right) {
        Joint::Continues
    } else if gap <= rounding(left) {
        Joint::CrossOver
    } else if gap <= rounding(left) + left.speed.source_len(frame / 2) {
        // Half a frame (`frame` long) at its speed: what fitting its length to the frame
        // grid moves its end by at most. At a high speed a few frames cut out at the cut
        // are no more: neither may read beyond its range.
        Joint::Fades
    } else {
        Joint::Cut
    }
}

/// How far the end of `left`'s media range may lie from where its right neighbour's
/// starts for the two to still play on exactly: what rounding a speed fitted to its
/// length moves it by (Speed of Range fits the speeds so that every clip keeps its
/// media range).
fn rounding(left: &Clip) -> Time {
    Time(left.duration.ticks() / 1_000_000 + 2)
}

/// Whether one voice plays both clips' channel mapping and effects alike: the same
/// settings, and no gain of their own (leveling and normalization measure each clip's
/// media range).
fn one_chain(left: &Clip, right: &Clip) -> bool {
    let effects = &left.audio.effects;
    *effects == right.audio.effects
        && left.audio.channels == right.audio.channels
        && !EffectChain::needs_analysis(effects)
}

/// Compare the actual neighboring-joint decisions without constructing voices or
/// cloning the run's first clip. Visual group edits can affect full Group equality
/// in `joint`, so audio-history compatibility must preserve these decisions too.
pub(crate) fn same_neighbors(
    old: &[Clip],
    old_index: usize,
    new: &[Clip],
    new_index: usize,
    frame: Time,
) -> bool {
    fn neighbors(clips: &[Clip], index: usize, frame: Time) -> [Joint; 2] {
        let before = index.checked_sub(1).map_or(Joint::Apart, |left| {
            joint(&clips[left], &clips[index], frame)
        });
        let after = clips
            .get(index + 1)
            .map_or(Joint::Apart, |right| joint(&clips[index], right, frame));
        [before, after]
    }
    neighbors(old, old_index, frame) == neighbors(new, new_index, frame)
}

/// How the clip `clips[index]` of a track (sorted, not overlapping) lies on the
/// timeline at `rate`, next to its neighbours, on a project whose frames are `frame`
/// long.
pub(crate) fn layout(clips: &[Clip], index: usize, rate: u32, frame: Time) -> Layout {
    let clip = &clips[index];
    let joint_at = |left: usize| match left.checked_add(1).filter(|r| *r < clips.len()) {
        Some(right) => joint(&clips[left], &clips[right], frame),
        None => Joint::Apart,
    };
    let before = |i: usize| i.checked_sub(1).map_or(Joint::Apart, joint_at);
    // The run of clips this one continues and is continued by.
    let (mut first, mut last) = (index, index);
    while before(first) == Joint::Continues {
        first -= 1;
    }
    while joint_at(last) == Joint::Continues {
        last += 1;
    }
    let p = params(clip);
    let fade = (JOINT_FADE_MS * 0.001 * rate as f64).round() as i64;
    let (start, end) = (
        first_sample_from(clip.start, rate),
        first_sample_from(clip.end(), rate),
    );
    // The run crosses over or fades where it starts and ends, and each of its clips
    // takes its share there: a clip shorter than the crossover leaves the rest of it to
    // the one continuing it. Only the run's first and last clips sound beyond their
    // samples.
    let (run_start, run_end) = (
        first_sample_from(clips[first].start, rate),
        first_sample_from(clips[last].end(), rate),
    );
    let fade_in = match before(first) {
        Joint::CrossOver => Some((run_start - fade, run_start + fade)),
        Joint::Fades => Some((run_start, run_start + fade)),
        _ => None,
    };
    let fade_out = match joint_at(last) {
        Joint::CrossOver => Some((run_end - fade, run_end + fade)),
        Joint::Fades => Some((run_end - fade, run_end)),
        _ => None,
    };
    // Timed like one clip from the run's start to its end.
    let mut run = clips[first].clone();
    run.duration = clips[last].end() - run.start;
    let mut first_sample = first_sample_from(run.start, rate);
    let (cross_in, cross_out) = (
        before(first) == Joint::CrossOver,
        joint_at(last) == Joint::CrossOver,
    );
    if cross_in {
        // It sounds before its first sample: the grid starts earlier, so that it plays
        // there as anywhere inside a clip (the first grain of a grid is pinned to its
        // start).
        first_sample -= lead_in(p, fade, rate);
    }
    let own = source_bounds(&run, rate);
    let mut bounds = own;
    // Crossing over, it reads on beyond the run's media range as far as the crossover
    // needs (and the resampler reaches).
    let beyond = crossover_reach(p, fade);
    if cross_in {
        bounds.0 -= beyond;
    }
    if cross_out {
        bounds.1 += beyond;
    }
    Layout {
        timing: Timing {
            params: p,
            // Only played when nothing is retimed (it differs between the parts of a
            // retimed run, which are timed alike).
            offset: if p.is_identity() {
                nearest_sample(clip.source_in - clip.start, rate)
            } else {
                0
            },
            first: first_sample,
            anchor: source_position(&run, first_sample, rate),
            bounds,
        },
        sounds: (
            match fade_in {
                Some(w) if index == first => w.0.min(start),
                _ => start,
            },
            match fade_out {
                Some(w) if index == last => w.1.max(end),
                _ => end,
            },
        ),
        fade_in,
        fade_out,
        continues: (before(index) == Joint::Continues).then(|| clips[index - 1].id),
        own,
        beyond: (
            cross_in.then(|| clips[first - 1].id),
            cross_out.then(|| clips[last + 1].id),
        ),
    }
}

/// Output frames between the start of a retimed grid and the first sample a voice
/// with `params` crossing over at its start plays (`fade` before its own first one):
/// enough for the stretch to start one grain early there (see [`SpeedShift::new`]),
/// also when it runs on the resampler's input at fewer frames than the output.
fn lead_in(params: ShiftParams, fade: i64, rate: u32) -> i64 {
    let (grain, _) = grain_size(params.tempo(), rate);
    let stretched_per_output = params.ratio().min(1.0);
    fade + ((grain as f64 + 18.0) / stretched_per_output).ceil() as i64
}

/// Source frames beyond its media range that a voice with `params` reads to play
/// `fade` samples past its end (or before its start): the media it plays meanwhile,
/// and what the resampler reaches on each side.
fn crossover_reach(params: ShiftParams, fade: i64) -> i64 {
    let speed = params.speed().factor();
    let resampler = 16.0 * params.ratio().max(1.0) + 16.0 * params.tempo();
    (fade as f64 * speed + resampler).ceil() as i64 + 2
}

/// The retiming stage of a voice.
enum Stage {
    /// Source sample = timeline sample + `offset`.
    Plain { offset: i64 },
    /// Retimed; output frame 0 of the shift is timeline sample `first`. `cursor` is
    /// the next source frame it reads.
    Shifted {
        shift: Box<SpeedShift>,
        first: i64,
        cursor: i64,
    },
}

impl Stage {
    /// The stage for `timing` delivering timeline samples from `at` on.
    fn new(timing: &Timing, rate: u32, at: i64) -> Self {
        match SpeedShift::new(
            rate,
            timing.params,
            timing.anchor,
            timing.bounds,
            at - timing.first,
        ) {
            Some(shift) => Stage::Shifted {
                cursor: shift.first_input(),
                shift: Box::new(shift),
                first: timing.first,
            },
            None => Stage::Plain {
                offset: timing.offset,
            },
        }
    }

    /// The next source frame it reads when it renders timeline sample `at` next.
    fn reads_from(&self, at: i64) -> i64 {
        match self {
            Stage::Plain { offset } => at + offset,
            Stage::Shifted { cursor, .. } => *cursor,
        }
    }

    /// Renders the timeline samples from `at` on into `out`, reading the source through
    /// `history`, weighed by `edges`.
    fn render(
        &mut self,
        voice: &mut ClipVoice,
        history: &mut History,
        edges: &Edges,
        at: i64,
        out: &mut [f32],
        control: &RenderControl<'_>,
    ) {
        if control.poll() {
            out.fill(0.0);
            return;
        }
        match self {
            Stage::Plain { offset } => {
                history.read(voice, at + *offset, out, control);
                if control.poll() {
                    out.fill(0.0);
                    return;
                }
                edges.apply(at + *offset, out);
            }
            Stage::Shifted { shift, cursor, .. } => shift.process(out, &mut |input| {
                history.read(voice, *cursor, input, control);
                if control.poll() {
                    input.fill(0.0);
                    return;
                }
                edges.apply(*cursor, input);
                *cursor += (input.len() / 2) as i64;
            }),
        }
    }
}

/// The source frames a voice delivered lately (interleaved stereo, at the output rate):
/// a new stage may start reading a little before the reader.
struct History {
    frames: VecDeque<f32>,
    /// Source index of the first kept frame.
    start: i64,
    /// Frames kept behind the reader.
    keep: i64,
    /// How often a stage wanted frames before the kept ones (tests).
    #[cfg(test)]
    short: i64,
}

impl History {
    /// Kept frames end where the reader is (`voice.next`).
    fn end(&self) -> i64 {
        self.start + (self.frames.len() / 2) as i64
    }

    /// The source frames from `from` on into `out`: those delivered before from the
    /// history, the rest from the voice.
    fn read(
        &mut self,
        voice: &mut ClipVoice,
        from: i64,
        out: &mut [f32],
        control: &RenderControl<'_>,
    ) {
        if control.poll() {
            out.fill(0.0);
            return;
        }
        let count = (out.len() / 2) as i64;
        // Ahead of the reader (a plain voice skipping a little): the frames in between
        // are kept too (the reader decodes and processes them either way).
        let mut skipped = [0.0f32; 1024];
        while voice.next < from {
            let frames = (from - voice.next).min(512) as usize;
            voice.render(voice.next, &mut skipped[..frames * 2], control);
            if control.poll() {
                out.fill(0.0);
                return;
            }
            self.frames.extend(skipped[..frames * 2].iter());
        }
        if from == voice.next {
            voice.render(from, out, control);
            if control.poll() {
                out.fill(0.0);
                return;
            }
            self.frames.extend(out.iter());
            return;
        }
        let kept = (voice.next - from).min(count);
        #[cfg(test)]
        if from < self.start {
            self.short += 1;
        }
        for (k, frame) in out[..kept as usize * 2]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .enumerate()
        {
            let index = from + k as i64;
            // Forgotten frames (only right after a change of stage) are silent.
            *frame = if index >= self.start {
                let at = (index - self.start) as usize * 2;
                [self.frames[at], self.frames[at + 1]]
            } else {
                [0.0; 2]
            };
        }
        if kept < count {
            let rest = &mut out[kept as usize * 2..];
            voice.render(voice.next, rest, control);
            if control.poll() {
                out.fill(0.0);
                return;
            }
            self.frames.extend(rest.iter());
        }
    }

    /// Forgets the frames before `index` (keeping at least `keep` behind the reader).
    fn forget_before(&mut self, index: i64) {
        let index = index.min(self.end() - self.keep);
        let drop = (index - self.start).clamp(0, (self.frames.len() / 2) as i64);
        if drop > 0 {
            self.frames.drain(..drop as usize * 2);
            self.start += drop;
        }
    }
}

/// A stage playing out after a change, fading out by timeline sample `end`.
struct Fading {
    stage: Stage,
    from: i64,
    end: i64,
}

/// One clip's audio on the timeline, addressed by timeline sample.
pub(crate) struct TimedVoice {
    pub(crate) voice: ClipVoice,
    history: History,
    rate: u32,
    stage: Stage,
    fading: Option<Fading>,
    /// What it plays, and what it changes to at the next sample it renders.
    timing: Timing,
    pending: Option<Timing>,
    /// How it weighs its neighbours' media.
    edges: Edges,
    /// Next timeline sample it renders.
    next: i64,
    scratch: Vec<f32>,
}

impl TimedVoice {
    /// A voice of `clip` (reading `stream` of `path`) timed by `timing` (see [`layout`])
    /// that renders from timeline sample `at` on, at the output `rate`.
    pub(crate) fn new(
        path: &Path,
        stream: usize,
        clip: &Clip,
        timing: Timing,
        rate: u32,
        at: i64,
        gain_db: Option<f32>,
    ) -> Self {
        Self::from_reader(clip, timing, rate, at, |first| {
            ClipVoice::new(path, stream, &clip.audio, rate, first, gain_db)
        })
    }

    pub(crate) fn from_reader(
        _clip: &Clip,
        timing: Timing,
        rate: u32,
        at: i64,
        reader: impl FnOnce(i64) -> ClipVoice,
    ) -> Self {
        let stage = Stage::new(&timing, rate, at);
        let first = stage.reads_from(at);
        let voice = reader(first);
        // Enough for any pitch at this speed to start a little before the reader (see
        // `Stage::new`): the stretch reads up to about two grains ahead and starts
        // about one grain behind its position, each scaled by its tempo.
        let speed = timing.params.speed().factor().max(1.0);
        let keep = ((0.25 + 0.25 * speed) * rate as f64) as i64;
        Self {
            voice,
            history: History {
                frames: VecDeque::new(),
                start: first,
                keep,
                #[cfg(test)]
                short: 0,
            },
            rate,
            stage,
            fading: None,
            timing,
            pending: None,
            edges: Edges::NONE,
            next: at,
            scratch: Vec::new(),
        }
    }

    /// Weighs the source frames it reads from now on by `edges`: what it reads of a
    /// neighbour's media while crossing over gets that neighbour's gain.
    pub(crate) fn set_edges(&mut self, edges: Edges) {
        self.edges = edges;
    }

    /// The timing it plays with (once a change has been taken over).
    fn target(&self) -> &Timing {
        self.pending.as_ref().unwrap_or(&self.timing)
    }

    /// Whether it plays with `timing`.
    pub(crate) fn plays(&self, timing: &Timing) -> bool {
        self.target() == timing
    }

    /// Whether the voice can go on with timeline sample `at`: right where it is, and a
    /// plain one also a little ahead (it skips there).
    pub(crate) fn continues_at(&self, at: i64, rate: u32) -> bool {
        let plain = matches!(self.stage, Stage::Plain { .. })
            && self.fading.is_none()
            && self.pending.is_none();
        self.next == at
            || (plain && at > self.next && at - self.next < MAX_SKIP_SECONDS * rate as i64)
    }

    /// Takes over changed settings of `clip`, keeping the reader and the effects'
    /// states. Another speed, pitch or neighbourhood (`timing`) replaces only the
    /// retiming where the voice is. `false` when the voice must be rebuilt: an effect
    /// was added or removed.
    pub(crate) fn update(&mut self, clip: &Clip, timing: Timing, key: Option<AnalysisKey>) -> bool {
        if !self.voice.update(&clip.audio, key) {
            return false;
        }
        if timing != *self.target() {
            self.pending = (timing != self.timing).then_some(timing);
        }
        true
    }

    /// Starts playing with `timing` at timeline sample `at`, gliding over from the
    /// stage playing now.
    fn change(&mut self, timing: Timing, at: i64) {
        let mut stage = Stage::new(&timing, self.rate, at);
        if stage.reads_from(at) < self.history.start {
            // Right after the voice started, it has not delivered as much as the new
            // stage reads before its position: that stage starts with what there is.
            #[cfg(test)]
            {
                self.history.short += 1;
            }
            let mut bounded = timing;
            bounded.bounds.0 = bounded.bounds.0.max(self.history.start);
            stage = Stage::new(&bounded, self.rate, at);
        }
        let old = std::mem::replace(&mut self.stage, stage);
        let length = (STAGE_FADE_MS * 0.001 * self.rate as f64).round() as i64;
        self.fading = Some(Fading {
            stage: old,
            from: at,
            end: at + length,
        });
        self.timing = timing;
    }

    /// Writes the frames from timeline sample `at` on into `out`.
    #[cfg(test)]
    pub(crate) fn render(&mut self, at: i64, out: &mut [f32]) {
        self.render_controlled(at, out, &RenderControl::never());
    }

    pub(crate) fn render_controlled(
        &mut self,
        at: i64,
        out: &mut [f32],
        control: &RenderControl<'_>,
    ) {
        debug_assert!(
            self.continues_at(at, self.rate),
            "voices play on: {at} after {}",
            self.next
        );
        let frames = (out.len() / 2) as i64;
        let mut done = 0;
        while done < frames {
            if control.poll() {
                out.fill(0.0);
                return;
            }
            let position = at + done;
            if self.fading.is_none()
                && let Some(timing) = self.pending.take()
            {
                self.change(timing, position);
            }
            let count = match &self.fading {
                Some(fading) => (fading.end - position).clamp(1, frames - done),
                None => frames - done,
            };
            let part = &mut out[done as usize * 2..(done + count) as usize * 2];
            let (voice, history, edges) = (&mut self.voice, &mut self.history, &self.edges);
            self.stage
                .render(voice, history, edges, position, part, control);
            if control.poll() {
                out.fill(0.0);
                return;
            }
            if let Some(fading) = &mut self.fading {
                self.scratch.resize(part.len(), 0.0);
                fading
                    .stage
                    .render(voice, history, edges, position, &mut self.scratch, control);
                if control.poll() {
                    out.fill(0.0);
                    return;
                }
                let length = (fading.end - fading.from) as f32;
                for (k, (new, old)) in part
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .zip(self.scratch.as_chunks::<2>().0)
                    .enumerate()
                {
                    let x = ((position + k as i64 - fading.from) as f32 + 0.5) / length;
                    let w = 0.5 - 0.5 * (std::f32::consts::PI * x).cos();
                    new[0] = w * new[0] + (1.0 - w) * old[0];
                    new[1] = w * new[1] + (1.0 - w) * old[1];
                }
                if position + count >= fading.end {
                    self.fading = None;
                }
            }
            done += count;
        }
        self.next = at + frames;
        // Keep what the stages still read.
        let next = self.next;
        let needed = self
            .fading
            .iter()
            .map(|f| f.stage.reads_from(next))
            .chain([self.stage.reads_from(next)])
            .min()
            .unwrap_or(next);
        self.history.forget_before(needed);
    }

    /// First timeline sample from `at` on that fully has the static gain just set (see
    /// [`ClipVoice::gain_settling`]).
    pub(crate) fn settled_from(&self, at: i64) -> i64 {
        let read = self.voice.next;
        let settled = read + self.voice.gain_settling(read);
        let mut from = at;
        for stage in self.fading.iter().map(|f| &f.stage).chain([&self.stage]) {
            from = from.max(match stage {
                Stage::Plain { offset } => settled - offset,
                Stage::Shifted { shift, first, .. } => first + shift.output_after_input(settled),
            });
        }
        if self.pending.is_some() {
            // The next stage starts reading before the reader: it gets the gain where
            // its glide is over.
            from = from.max(at + (STAGE_FADE_MS * 0.001 * self.rate as f64) as i64);
        }
        from
    }

    /// How often a stage wanted source frames the voice no longer had (tests).
    #[cfg(test)]
    fn short(&self) -> i64 {
        self.history.short
    }
}

/// How `clip` sounds: its speed and pitch.
fn params(clip: &Clip) -> ShiftParams {
    ShiftParams::new(clip.speed, clip.audio.pitch, clip.audio.keep_pitch)
}

/// Source position (frames at `rate`: index and fraction) that timeline sample `n`
/// plays: `source_in + (n / rate − start) · speed`, exactly (in units of
/// `1 / (TICKS_PER_SECOND · 10⁶)` frames).
fn source_position(clip: &Clip, n: i64, rate: u32) -> (i64, f64) {
    let m = clip.speed.ppm() as i128;
    let tps = TICKS_PER_SECOND as i128;
    let numerator = rate as i128
        * (clip.source_in.ticks() as i128 * PPM - clip.start.ticks() as i128 * m)
        + n as i128 * tps * m;
    let denominator = tps * PPM;
    (
        numerator.div_euclid(denominator) as i64,
        numerator.rem_euclid(denominator) as f64 / denominator as f64,
    )
}

/// The source frames (at `rate`) the clip plays: those whose time lies in its media
/// range `[source_in, source_out)`. Nothing outside them is heard, not even by a grain
/// or a filter reaching across the edge, unless the clip crosses over there with a
/// neighbour whose media plays on in its own ([`Joint::CrossOver`]). The two parts of a
/// split clip divide the frames between them exactly.
fn source_bounds(clip: &Clip, rate: u32) -> (i64, i64) {
    (
        first_sample_from(clip.source_in, rate),
        first_sample_from(clip.source_out(), rate),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::timeline::Timeline;
    use ct_model::{ClipSource, FrameRate, MediaId, Speed};

    /// A frame of the projects here.
    fn frame() -> Time {
        FrameRate::FPS_30.frame_duration()
    }

    /// How the clips of track 0 meet, left to right.
    fn joints(timeline: &Timeline) -> Vec<Joint> {
        let clips = &timeline.tracks[0].clips;
        clips
            .windows(2)
            .map(|w| joint(&w[0], &w[1], frame()))
            .collect()
    }

    #[test]
    fn split_retimed_clips_continue_each_other() {
        let s = Time::from_seconds;
        let mut timeline = Timeline::with_tracks(1);
        let mut whole = clip(0.5, 2.0, 1.5);
        whole.duration = s(4.0);
        let id = timeline.insert_clip(0, whole).unwrap();
        timeline.split(&[id], s(1.234_567)).unwrap();
        let right = timeline.tracks[0].clips[1].id;
        timeline.split(&[right], s(2.5)).unwrap();
        assert_eq!(joints(&timeline), [Joint::Continues; 2]);
        // All three parts are timed like the clip they were cut from, and the later
        // ones take over the voice of the one before.
        let clips = &timeline.tracks[0].clips;
        let whole = layout(
            std::slice::from_ref(&{
                let mut c = clips[0].clone();
                c.duration = clips[2].end() - c.start;
                c
            }),
            0,
            48_000,
            frame(),
        );
        for (index, left) in [(0, None), (1, Some(clips[0].id)), (2, Some(clips[1].id))] {
            let part = layout(clips, index, 48_000, frame());
            assert_eq!(part.timing, whole.timing, "part {index}");
            assert_eq!(part.continues, left);
            assert!(!part.fades_within(i64::MIN / 2, i64::MAX / 2));
            assert_eq!(part.beyond, (None, None));
        }
        // The same effects on every part are handed over with the voice.
        let mut compressed = timeline.clone();
        for c in &mut compressed.tracks[0].clips {
            c.audio.effects.compressor = Some(Default::default());
        }
        assert_eq!(joints(&compressed), [Joint::Continues; 2]);

        // Another pitch, other effects or a gap between them: they no longer sound as
        // one, and the retimed ones cross over where they touch.
        let mut pitched = timeline.clone();
        pitched.tracks[0].clips[1].audio.pitch = 2.0;
        assert_eq!(joints(&pitched), [Joint::CrossOver; 2]);
        compressed.tracks[0].clips[2].audio.effects.compressor = None;
        assert_eq!(joints(&compressed), [Joint::Continues, Joint::CrossOver]);
        compressed.tracks[0].clips[2].audio.effects =
            compressed.tracks[0].clips[1].audio.effects.clone();
        if let Some(c) = &mut compressed.tracks[0].clips[2].audio.effects.compressor {
            c.threshold_db -= 6.0;
        }
        assert_eq!(joints(&compressed), [Joint::Continues, Joint::CrossOver]);
        // Every part is leveled or normalized on its own media range, at a gain of its
        // own: the next part cannot take over the voice where it starts.
        for (leveling, normalize) in [(true, false), (false, true)] {
            let mut leveled = timeline.clone();
            for c in &mut leveled.tracks[0].clips {
                let effects = &mut c.audio.effects;
                effects.leveling = leveling.then(Default::default);
                effects.normalize = normalize.then(Default::default);
            }
            assert_eq!(joints(&leveled), [Joint::CrossOver; 2]);
        }
        let mut moved = timeline.clone();
        moved.tracks[0].clips[2].start += s(0.5);
        assert_eq!(joints(&moved), [Joint::Continues, Joint::Apart]);
        // At normal speed the parts of a split clip meet sample-exactly as they are.
        let mut normal = timeline.clone();
        for c in &mut normal.tracks[0].clips {
            c.speed = Speed::NORMAL;
        }
        assert_eq!(joints(&normal)[0], Joint::Cut);
        // Stills make no sound.
        let mut still = timeline.clone();
        still.tracks[0].clips[1].speed = Speed::STILL;
        assert_eq!(joints(&still), [Joint::Apart; 2]);
    }

    #[test]
    fn crossovers_reach_beyond_the_cut_on_both_sides() {
        let s = Time::from_seconds;
        let mut timeline = Timeline::with_tracks(1);
        let mut left = clip(0.0, 1.0, 1.0);
        left.duration = s(1.0);
        let mut right = clip(1.0, 2.0, 2.0);
        right.duration = s(0.5);
        timeline.insert_clip(0, left).unwrap();
        timeline.insert_clip(0, right).unwrap();
        assert_eq!(joints(&timeline), [Joint::CrossOver]);
        let clips = &timeline.tracks[0].clips;
        let (a, b) = (
            layout(clips, 0, 48_000, frame()),
            layout(clips, 1, 48_000, frame()),
        );
        // 2.5 ms on each side of the cut at sample 48 000.
        assert_eq!(a.sounds, (0, 48_120));
        assert_eq!(b.sounds, (47_880, 72_120 - 120));
        for n in 47_880..48_120 {
            let sum = a.share(n) + b.share(n);
            assert!((sum - 1.0).abs() < 1e-6, "{n}: {sum}");
        }
        assert_eq!((a.share(47_879), b.share(48_120)), (1.0, 1.0));
        assert!(b.share(47_880) < 0.001 && a.share(48_119) < 0.001);
        // The retimed clip reads a little media before its range for that, the other
        // one a little after its range: each the other's media.
        let (lo, _) = source_bounds(&clips[1], 48_000);
        assert!(b.timing.bounds.0 < lo && b.timing.bounds.0 > lo - 2_000);
        assert_eq!((a.own, b.own.0), (source_bounds(&clips[0], 48_000), lo));
        assert_eq!(a.beyond, (None, Some(clips[1].id)));
        assert_eq!(b.beyond, (Some(clips[0].id), None));
    }

    #[test]
    fn a_part_shorter_than_the_crossover_leaves_the_rest_to_the_next() {
        // 1×, then 2× (split 58 samples after its start or before its end, less than
        // the crossover), then 1× again, the media playing on throughout. At every
        // sample the shares of the clips sounding there add up to one.
        let at = |n: i64| Time::from_samples(n, 48_000);
        for cut in [48_058, 72_000 - 58] {
            let mut timeline = Timeline::with_tracks(1);
            let mut normal = clip(0.0, 1.0, 1.0);
            normal.duration = at(48_000);
            let mut fast = clip(0.0, 2.0, 2.0);
            (fast.start, fast.duration) = (at(48_000), at(24_000));
            let mut after = clip(0.0, 3.0, 1.0);
            (after.start, after.duration) = (at(72_000), at(48_000));
            for c in [normal, fast, after] {
                timeline.insert_clip(0, c).unwrap();
            }
            let id = timeline.tracks[0].clips[1].id;
            timeline.split(&[id], at(cut)).unwrap();
            assert_eq!(
                joints(&timeline),
                [Joint::CrossOver, Joint::Continues, Joint::CrossOver]
            );
            let clips = &timeline.tracks[0].clips;
            let layouts: Vec<Layout> = (0..clips.len())
                .map(|i| layout(clips, i, 48_000, frame()))
                .collect();
            for n in 47_000..73_000 {
                let sum: f32 = layouts
                    .iter()
                    .filter(|l| l.sounds.0 <= n && n < l.sounds.1)
                    .map(|l| l.share(n))
                    .sum();
                assert!((sum - 1.0).abs() < 1e-6, "cut at {cut}, sample {n}: {sum}");
            }
            // The parts sound beyond their own samples only at the run's ends.
            assert_eq!(layouts[1].sounds, (48_000 - 120, cut));
            assert_eq!(layouts[2].sounds, (cut, 72_000 + 120));
        }
    }

    #[test]
    fn only_neighbours_playing_on_exactly_cross_over() {
        let s = Time::from_seconds;
        let grid = FrameRate::FPS_30;
        let mut timeline = Timeline::with_tracks(1);
        let mut whole = clip(0.0, 2.0, 1.0);
        whole.duration = s(4.0);
        let id = timeline.insert_clip(0, whole).unwrap();
        timeline.split(&[id], s(1.234_567)).unwrap();
        let (left, right) = (
            timeline.tracks[0].clips[0].id,
            timeline.tracks[0].clips[1].id,
        );
        // Speed of Range keeps every part's media range: they play on exactly (give or
        // take the rounding of the fitted speeds) and cross over.
        let mut ranged = timeline.clone();
        ranged
            .speed_range(s(0.5), s(3.0), Speed::from_factor(1.37), Some(grid), None)
            .unwrap();
        assert_eq!(ranged.tracks[0].clips.len(), 4);
        assert_eq!(joints(&ranged), [Joint::CrossOver; 3]);

        // The parts retimed one by one on the frame grid: the left one's media range
        // ends up to half a frame of media away from where the right one's starts. They
        // fade out and in, each within its own media range.
        let mut retimed = timeline.clone();
        retimed
            .set_speed(&[left], Speed::from_factor(1.37), Some(grid))
            .unwrap();
        retimed
            .set_speed(&[right], Speed::from_factor(0.61), Some(grid))
            .unwrap();
        let clips = &retimed.tracks[0].clips;
        assert_ne!(clips[0].source_out(), clips[1].source_in);
        assert_eq!(joints(&retimed), [Joint::Fades]);
        let (a, b) = (
            layout(clips, 0, 48_000, frame()),
            layout(clips, 1, 48_000, frame()),
        );
        let cut = first_sample_from(clips[1].start, 48_000);
        assert_eq!((a.sounds.1, b.sounds.0), (cut, cut));
        assert!(a.share(cut - 121) == 1.0 && a.share(cut - 1) < 0.001);
        assert!(b.share(cut) < 0.001 && b.share(cut + 120) == 1.0);

        // A frame cut out between two clips at twice the speed is as much media as half
        // a frame of slack there: they fade. After a clip at normal speed it is more: a
        // hard cut. Another recording: a hard cut too.
        let cut_out = |left_speed: f64| {
            let mut timeline = Timeline::with_tracks(1);
            let mut left = clip(0.0, 2.0, left_speed);
            left.duration = s(1.0 / left_speed);
            let mut right = clip(1.0 / left_speed, 3.0, 2.0);
            right.source_in += frame();
            timeline.insert_clip(0, left).unwrap();
            timeline.insert_clip(0, right).unwrap();
            timeline
        };
        let (doubled, normal) = (cut_out(2.0), cut_out(1.0));
        assert_eq!(joints(&doubled), [Joint::Fades]);
        assert_eq!(joints(&normal), [Joint::Cut]);
        let mut other = retimed.clone();
        if let ClipSource::Media { media, .. } = &mut other.tracks[0].clips[1].source {
            *media = MediaId(2);
        }
        assert_eq!(joints(&other), [Joint::Cut]);

        // Fading or cutting, nothing beyond either range is read.
        for timeline in [&retimed, &doubled, &normal, &other] {
            let clips = &timeline.tracks[0].clips;
            for index in [0, 1] {
                let part = layout(clips, index, 48_000, frame());
                assert_eq!(part.timing.bounds, source_bounds(&clips[index], 48_000));
                assert_eq!(part.beyond, (None, None));
            }
        }
    }

    #[test]
    fn edges_weigh_the_neighbours_media() {
        let edges = Edges {
            lo: 10,
            before: 0.5,
            hi: 13,
            after: 2.0,
        };
        let mut frames = [1.0f32; 2 * 6];
        edges.apply(8, &mut frames);
        assert_eq!(
            frames,
            [0.5, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 2.0]
        );
        let mut frames = [1.0f32; 2 * 2];
        edges.apply(11, &mut frames);
        assert_eq!(frames, [1.0; 4]);
        Edges::NONE.apply(-5, &mut frames);
        assert_eq!(frames, [1.0; 4]);
    }

    #[test]
    fn a_new_pitch_starts_with_what_the_voice_delivered_lately() {
        // Whatever the speed and pitch, a voice that has played a while and changes to
        // any other pitch finds every source frame the new stage reads first among
        // those it keeps.
        let rate = 48_000;
        let pitches = [
            (-12.0, true),
            (0.0, true),
            (12.0, true),
            (-12.0, false),
            (0.0, false),
            (12.0, false),
        ];
        for speed in [0.1, 0.5, 1.0, 2.0, 4.0, 10.0] {
            for from in pitches {
                for to in pitches {
                    let mut c = clip(0.0, 1.0, speed);
                    c.duration = Time::from_seconds(100.0);
                    let set = |c: &mut Clip, (semitones, keep_pitch): (f32, bool)| {
                        c.audio.pitch = semitones;
                        c.audio.keep_pitch = keep_pitch;
                    };
                    set(&mut c, from);
                    let timing = layout(std::slice::from_ref(&c), 0, rate, frame()).timing;
                    // The file is missing: the voice plays silence but keeps its books.
                    let path = Path::new("missing-voice.wav");
                    let mut voice = TimedVoice::new(path, 0, &c, timing, rate, 0, None);
                    // Long enough to have forgotten the frames it read first.
                    let kept = voice.history.keep as f64 / rate as f64;
                    let played = ((kept + 0.25) / speed * rate as f64) as i64;
                    let mut out = vec![0.0f32; 4_800 * 2];
                    let mut at = 0;
                    while at < played {
                        voice.render(at, &mut out);
                        at += 4_800;
                    }
                    assert!(voice.history.start > voice.voice.next - voice.history.keep - 1);
                    set(&mut c, to);
                    let timing = layout(std::slice::from_ref(&c), 0, rate, frame()).timing;
                    assert!(voice.update(&c, timing, None));
                    for _ in 0..2 {
                        voice.render(at, &mut out);
                        at += 4_800;
                    }
                    assert_eq!(voice.short(), 0, "{speed}× from {from:?} to {to:?}");
                }
            }
        }
    }

    fn clip(start: f64, source_in: f64, speed: f64) -> Clip {
        let mut clip = Clip::new(
            Time::from_seconds(start),
            Time::from_seconds(1.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            },
            Time::from_seconds(source_in),
            Some(Time::from_seconds(100.0)),
        );
        clip.speed = Speed::from_factor(speed);
        clip
    }

    #[test]
    fn source_positions_follow_the_clip_mapping() {
        // 1.5×, from 2 s of media at 1 s on the timeline: sample 48 000 plays media
        // frame 96 000, sample 48 001 frame 96 001.5.
        let c = clip(1.0, 2.0, 1.5);
        assert_eq!(source_position(&c, 48_000, 48_000), (96_000, 0.0));
        assert_eq!(source_position(&c, 48_001, 48_000), (96_001, 0.5));
        // At 44.1 kHz too, and for a start between two samples.
        let c = clip(1.0 / 3.0, 0.0, 0.5);
        let first = first_sample_from(c.start, 44_100);
        assert_eq!(first, 14_700);
        assert_eq!(source_position(&c, first, 44_100), (0, 0.0));
        assert_eq!(source_position(&c, first + 3, 44_100), (1, 0.5));
        // Before the clip: negative positions floor.
        assert_eq!(source_position(&c, first - 1, 44_100), (-1, 0.5));
        // Agrees with the clip's own mapping (which rounds down to a tick).
        let c = clip(0.123_456, 7.654_321, 2.345_678);
        for n in [5_926, 6_000, 50_000, 51_234] {
            let (index, frac) = source_position(&c, n, 48_000);
            let exact = c.source_time(Time::from_samples(n, 48_000));
            let frames = exact.ticks() as f64 * 48_000.0 / TICKS_PER_SECOND as f64;
            assert!(
                (index as f64 + frac - frames).abs() < 1e-3,
                "{n}: {index} + {frac} vs {frames}"
            );
        }
    }

    #[test]
    fn bounds_are_the_samples_inside_the_media_range() {
        let c = clip(0.0, 1.0, 2.0);
        // Two seconds of media from 1 s.
        assert_eq!(source_bounds(&c, 48_000), (48_000, 144_000));
        // A range between samples keeps the samples inside it: 11 (10 is a tick
        // early) to 110 (a tick before the end).
        let mut c = clip(0.0, 0.0, 1.0);
        c.source_in = Time::from_samples(10, 48_000) + Time(1);
        c.duration = Time::from_samples(100, 48_000);
        assert_eq!(source_bounds(&c, 48_000), (11, 111));
        // Split anywhere, the parts share no sample and leave none out.
        let mut whole = clip(0.25, 0.5, 1.5);
        whole.duration = Time::from_seconds(2.0);
        for cut in [0.5, 1.234_567, 1.0 / 3.0 + 0.4] {
            let t = Time::from_seconds(cut);
            let (mut left, mut right) = (whole.clone(), whole.clone());
            left.duration = t - whole.start;
            right.source_in = whole.source_time(t);
            right.start = t;
            right.duration = whole.end() - t;
            let (a, b) = (source_bounds(&left, 48_000), source_bounds(&right, 48_000));
            assert_eq!(a.1, b.0, "cut at {cut}");
            assert_eq!((a.0, b.1), source_bounds(&whole, 48_000), "cut at {cut}");
        }
    }
}
