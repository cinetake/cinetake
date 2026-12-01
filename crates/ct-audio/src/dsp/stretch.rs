//! Time stretching without a pitch change: WSOLA (waveform-similarity overlap-add).
//!
//! The output is a sequence of grains of the input, overlapped by half their length
//! under a Hann window. Grain `k` covers output frames `[k·H, k·H + N)` and is centred
//! on the input position the output plays there nominally; within a small tolerance
//! its exact start is chosen where the input best continues the previous grain, so
//! that the waveforms join without cancelling. Every position is computed from the
//! grain's absolute index, so the timing never drifts, and the result depends only on
//! the input, the tempo, the anchor and the first output frame: not on how the output
//! is pulled.
//!
//! What it does to short sounds: slowed down, each stretch of input plays in several
//! overlapping grains (up to ten at 0.1×), so a click is repeated (twice within about
//! 20 ms at 0.5×) and a burst gets longer at both ends. Below 0.5× that would bring
//! sounds a tenth of a second early and end them as late, so there the grains are
//! placed in time (`Wsola::in_time`): where a sound starts (its power rising tenfold
//! over the loudest millisecond of the 20 before) or ends (where it has died away to
//! what follows it, once the next 20 ms are ten times quieter than the 20 before), a
//! grain that would play it early or late reads elsewhere: before the sound, after it,
//! or where the sound lies late or early enough in it, and no further from where it
//! belongs than that. Every grain stays whole, so what sounds under the sound (room
//! tone, music) plays on without a gap. Sounds then start at their time, give or take a
//! few milliseconds, and end within about 20 ms of it, and a click plays at most twice.
//! Right after a sound's end, what follows it plays a little early (in the grains that
//! keep the end in time, which may hold the sound's last few milliseconds at their
//! very start, under what follows). Where one sound starts within a grain length (50 ms
//! of media) of another's end, no whole grain fits in between: a grain then stops short
//! of the second sound if what lies between them is quiet; otherwise the second sound
//! may come early and the first end late, as without the placement. The same holds for
//! a sound within a grain length of the clip's first or last sample, where no grain
//! fits before or after it, and for a sound starting less than about 22 ms after a
//! louder one, which is not told apart from it. Sped up, grains skip what
//! lies between them (at 4× a grain reads 80 ms of every 160 ms), so a sound shorter
//! than the gap may be lost. The centre of a sound stays where it belongs. Channels in
//! opposite phase cancel in the mono sum the search uses: their grains are not
//! aligned.

use super::speed::Input;

/// Below this tempo the grains are placed so that sounds start and end in time.
const IN_TIME_BELOW: f64 = 0.5;
/// Blocks (of 1 ms) the level analysis compares a block with on either side.
const CONTEXT: usize = 20;
/// A sound starts where a block's power is this many times that of the loudest block
/// before it, and comes to its end where the loudest block after it is this many times
/// quieter.
const RISE: f64 = 10.0;
/// About −66 dBFS on each channel: quieter blocks neither start nor end a sound.
const FLOOR: f64 = 1e-6;
/// How much later than its time (seconds) a sound may end. A sound never starts early;
/// it fades out over part of the grain that ends it, so held a little longer it ends
/// about in time.
const LATE: f64 = 0.015;
/// Most of a grain's start where it may still hold the end of a sound late: there its
/// window stays under a tenth (−20 dB).
const FAINT: f64 = 0.1;
/// What follows the end of a sound at most (power relative to the sound's, −30 dB) for
/// a grain to stop there short of the next sound.
const QUIET: f64 = 1e-3;

/// Grain length `N` (even) and search tolerance `Δ` in frames at `rate` for `tempo`
/// input frames per output frame: longer grains at the extremes give fewer artefacts.
pub fn grain_size(tempo: f64, rate: u32) -> (usize, usize) {
    let frames = |ms: f64| ms * 0.001 * rate as f64;
    let (grain, tolerance) = if tempo < 0.5 {
        (frames(50.0), frames(12.0))
    } else if tempo <= 2.0 {
        (frames(40.0), frames(10.0))
    } else if tempo < 4.0 {
        let grain = frames(20.0 * tempo);
        (grain, grain / 4.0)
    } else {
        (frames(80.0), frames(20.0))
    };
    let half = ((grain / 2.0).round() as usize).max(1);
    (half * 2, tolerance.round() as usize)
}

/// WSOLA over interleaved stereo frames. Similarity is measured on the mono sum, so
/// both channels use the same grain positions and the stereo image stays.
pub struct Wsola {
    tempo: f64,
    grain: usize,
    hop: usize,
    tolerance: usize,
    /// Periodic Hann window (its two halves add up to one), and the window of a clip's
    /// first grain, whose first half is flat: the clip's first sample comes out as it
    /// is.
    window: Vec<f32>,
    first_window: Vec<f32>,
    /// Input position of output frame 0.
    anchor: f64,
    bounds: (i64, i64),
    input: Input,
    /// The first grain, the next one to add, and the input start of the previous one.
    first_grain: i64,
    next_grain: i64,
    previous: i64,
    /// Overlap-added output from frame `out_start` on; frames before
    /// `next_grain · hop` are final.
    out: Vec<f32>,
    out_start: i64,
    /// Next output frame [`Self::process`] delivers.
    next: i64,
    // Scratch buffers of the search.
    region: Vec<f32>,
    target: Vec<f32>,
    coarse: Vec<f32>,
    coarse_target: Vec<f32>,
    /// Slowed down (below [`IN_TIME_BELOW`]): the block of the level analysis, and how
    /// late a sound may end ([`LATE`] in output frames).
    in_time: bool,
    block: usize,
    late: f64,
    /// Where the next grain stops (input frame), when it may not play on into a sound
    /// that starts there (see [`Self::in_time`]).
    stop: Option<i64>,
    // Scratch buffers of the placement in time.
    powers: Vec<f64>,
    changes: Vec<(i64, Change)>,
    excluded: Vec<(i64, i64)>,
    stopped: Vec<f32>,
}

/// Where a sound starts or ends in the input.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Change {
    Starts,
    /// With the power of what follows relative to the sound's.
    Ends(f64),
}

/// Share of a grain's start where its window keeps a sound ended there under what
/// follows it (`quiet`, its power relative to the sound's), at most [`FAINT`]: a grain
/// may hold the sound's last frames there, late but no louder than what follows.
fn faint(quiet: f64) -> f64 {
    // The window rises as sin²(π·x).
    (quiet.sqrt().sqrt().min(1.0).asin() / std::f64::consts::PI).min(FAINT)
}

impl Wsola {
    /// A stretch at `tempo` input frames per output frame whose output frame 0 plays
    /// input position `anchor` (index plus fraction), reading only input frames within
    /// `bounds` (`[lo, hi)`; everything outside is silent), with `start` the first
    /// output frame it delivers.
    pub fn new(rate: u32, tempo: f64, anchor: f64, bounds: (i64, i64), start: i64) -> Self {
        let (grain, tolerance) = grain_size(tempo, rate);
        let hop = grain / 2;
        let mut window = vec![0.0f32; grain];
        for i in 0..hop {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / grain as f64).cos();
            window[i] = w as f32;
            window[i + hop] = 1.0 - w as f32;
        }
        let mut first_window = window.clone();
        first_window[..hop].fill(1.0);
        // Started later in the clip, it starts one grain early (unsearched): output from
        // the next grain on has both of its overlapping grains.
        let first_grain = (start.max(0) / hop as i64 - 1).max(0);
        let mut wsola = Self {
            tempo,
            grain,
            hop,
            tolerance,
            window,
            first_window,
            anchor,
            bounds,
            input: Input::new(bounds, 0),
            first_grain,
            next_grain: first_grain,
            previous: 0,
            out: Vec::new(),
            out_start: start.min(first_grain * hop as i64),
            next: start,
            region: Vec::new(),
            target: Vec::new(),
            coarse: Vec::new(),
            coarse_target: Vec::new(),
            in_time: tempo < IN_TIME_BELOW,
            block: (rate as usize / 1_000).max(1),
            late: LATE * rate as f64,
            stop: None,
            powers: Vec::new(),
            changes: Vec::new(),
            excluded: Vec::new(),
            stopped: Vec::new(),
        };
        // The second grain's candidates may lie before the first grain.
        let first = wsola
            .first_position()
            .min(wsola.earliest_read(first_grain))
            .min(wsola.earliest_read(first_grain + 1));
        wsola.input = Input::new(bounds, first);
        wsola
    }

    /// Grain length in frames.
    pub fn grain(&self) -> usize {
        self.grain
    }

    /// Search tolerance in frames.
    pub fn tolerance(&self) -> usize {
        self.tolerance
    }

    /// Input frames per output frame.
    pub fn tempo(&self) -> f64 {
        self.tempo
    }

    /// Output frames made so far (from output frame 0 on).
    #[cfg(test)]
    pub(crate) fn produced(&self) -> i64 {
        self.next_grain * self.hop as i64
    }

    /// First input frame it reads (where the caller's reader starts).
    pub fn first_input(&self) -> i64 {
        self.input.first_read()
    }

    /// The next `out.len() / 2` output frames (interleaved stereo); `read` delivers the
    /// next input frames, contiguous from [`Self::first_input`] on.
    pub fn process(&mut self, out: &mut [f32], read: &mut dyn FnMut(&mut [f32])) {
        let until = self.next + (out.len() / 2) as i64;
        self.produce(until, read);
        out.copy_from_slice(self.frames(self.next, out.len() / 2));
        self.next = until;
        self.release_before(until);
    }

    /// Makes the output frames before `until` final.
    pub(crate) fn produce(&mut self, until: i64, read: &mut dyn FnMut(&mut [f32])) {
        while self.next_grain * (self.hop as i64) < until {
            self.add_grain(read);
        }
    }

    /// The final output frames `[from, from + count)` (interleaved stereo).
    pub(crate) fn frames(&self, from: i64, count: usize) -> &[f32] {
        debug_assert!(from + count as i64 <= self.next_grain * self.hop as i64);
        let at = (from - self.out_start) as usize * 2;
        &self.out[at..at + count * 2]
    }

    /// Forgets the output frames before `index`.
    pub(crate) fn release_before(&mut self, index: i64) {
        let index = index.min(self.next_grain * self.hop as i64);
        let drop = ((index - self.out_start).max(0) as usize).min(self.out.len() / 2);
        if drop > 0 {
            self.out.drain(..drop * 2);
            self.out_start += drop as i64;
        }
    }

    /// Input frames before its nominal position that an output frame may read: the
    /// grain's offset from its nominal position, its length and the tolerance
    /// (generous; for bookkeeping).
    pub(crate) fn reach(&self) -> f64 {
        self.grain as f64 * (1.0 + (self.tempo - 1.0).abs())
            + self.tolerance as f64
            + 1.0
            + self.in_time_reach() as f64
    }

    /// Input frames before its candidates that placing a grain in time reads: how far
    /// it moves them, and the blocks the level analysis compares with.
    fn in_time_reach(&self) -> i64 {
        if self.in_time {
            (self.hop + self.tolerance + (CONTEXT + 2) * self.block) as i64
        } else {
            0
        }
    }

    /// First input frame grain `k` may read.
    fn earliest_read(&self, k: i64) -> i64 {
        self.candidates(k).0 - self.in_time_reach()
    }

    /// Nominal input start of grain `k`: centred on the input position its centre
    /// plays. Computed from `k`, so no error accumulates.
    fn nominal(&self, k: i64) -> f64 {
        let half = self.hop as f64;
        self.anchor + (k as f64 * half + half) * self.tempo - half
    }

    /// Range of input starts grain `k` may have: the tolerance around its nominal
    /// start. Near the edges of the bounds the range moves inwards rather than
    /// shrinking, so that grains there still join their neighbours smoothly.
    fn candidates(&self, k: i64) -> (i64, i64) {
        let (lo, hi) = self.bounds;
        let top = (hi - self.grain as i64).max(lo);
        let tolerance = self.tolerance as i64;
        let centre = (self.nominal(k).round() as i64)
            .min(top - tolerance)
            .max(lo + tolerance);
        (
            (centre - tolerance).clamp(lo, top),
            (centre + tolerance).clamp(lo, top),
        )
    }

    /// Input start of the first grain: a clip's first grain starts at the anchor, a
    /// later one (a voice started inside the clip) at its nominal start.
    fn first_position(&self) -> i64 {
        let (lo, hi) = self.bounds;
        let top = (hi - self.grain as i64).max(lo);
        let at = if self.first_grain == 0 {
            self.anchor
        } else {
            self.nominal(self.first_grain)
        };
        (at.round() as i64).clamp(lo, top)
    }

    fn add_grain(&mut self, read: &mut dyn FnMut(&mut [f32])) {
        let k = self.next_grain;
        let (grain, hop) = (self.grain as i64, self.hop as i64);
        let c = if k == self.first_grain {
            let at = self.first_position();
            // A clip's first grain starts with its first sample, whatever it holds.
            if self.in_time && k > 0 {
                self.in_time(k, (at, at), read).0
            } else {
                at
            }
        } else {
            let mut range = self.candidates(k);
            if self.in_time {
                range = self.in_time(k, range, read);
            }
            let (from, to) = range;
            // The candidates' grains and the previous grain's continuation (each plus
            // the three frames the coarse search sums up after it).
            self.input
                .need((to + grain).max(self.previous + grain + 3), read);
            self.search(k, from, to)
        };
        self.input.need(c + grain, read);

        let base = (k * hop - self.out_start) as usize;
        let end = (base + self.grain) * 2;
        if self.out.len() < end {
            self.out.resize(end, 0.0);
        }
        let mut window = if k == 0 {
            &self.first_window
        } else {
            &self.window
        };
        if let Some(stop) = self.stop.take()
            && (c + 1..c + grain).contains(&stop)
        {
            // It fades out over the block before `stop` and is silent from there on.
            let at = (stop - c) as usize;
            let fade = self.block.min(at);
            self.stopped.clear();
            self.stopped.extend_from_slice(window);
            for (i, w) in self.stopped[at - fade..at].iter_mut().enumerate() {
                let x = (i as f64 + 0.5) / fade as f64;
                *w *= (0.5 + 0.5 * (std::f64::consts::PI * x).cos()) as f32;
            }
            self.stopped[at..].fill(0.0);
            window = &self.stopped;
        }
        let frames = self.input.slice(c, self.grain);
        for ((o, x), w) in self.out[base * 2..end]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(frames.as_chunks::<2>().0)
            .zip(window)
        {
            o[0] += w * x[0];
            o[1] += w * x[1];
        }
        self.previous = c;
        self.next_grain += 1;
        // Later grains read from their candidates and this grain's continuation on.
        let from = self.earliest_read(k + 1);
        self.input.release_before((c + hop).min(from));
    }

    /// The starts `range` (`from..=to`) of grain `k`, moved where the grain plays no
    /// sound before its start or more than [`LATE`] after its end ([`changes`]): a grain
    /// that would play a sound too early must end before it or hold it late enough, and
    /// one that would play a sound too late must start after it or hold its end early
    /// enough (or hold only its last frames at its very start, no louder than what
    /// follows them: [`faint`]). Only the excluded edge of the range moves, by up to a
    /// hop and the tolerance, as little as it can, keeping a few starts ([`Self::least`])
    /// for the search to continue the previous grain (or to skip a click it would hold
    /// late: [`Self::past_an_end`]): the grain stays whole, what sounds under the sound
    /// plays on, and as near its own time as it can.
    ///
    /// Where a sound starts less than a grain after another one ends, no whole grain fits
    /// in between. If what lies between them is quiet ([`QUIET`]), the grain stops
    /// short of the later sound there ([`Self::stop`]), so that both stay in time: only
    /// the quiet gap is cut. Where no start within reach plays every sound in time
    /// otherwise (near the edges of the bounds, or between sounds with more than quiet in
    /// between), the range stays.
    fn in_time(
        &mut self,
        k: i64,
        range: (i64, i64),
        read: &mut dyn FnMut(&mut [f32]),
    ) -> (i64, i64) {
        let (lo, hi) = self.bounds;
        let grain = self.grain as i64;
        let top = (hi - grain).max(lo);
        let reach = (self.hop + self.tolerance) as i64;
        let extent = ((range.0 - reach).max(lo), (range.1 + reach).min(top));
        // Every grain within the extent, with the context of the analysis around it.
        let margin = ((CONTEXT + 1) * self.block) as i64;
        let until = extent.1 + grain + margin;
        self.input.need(until, read);
        let from = (extent.0 - margin).max(self.input.buffered_from());
        let frames = self.input.slice(from, (until - from) as usize);
        changes(
            frames,
            from,
            self.bounds,
            self.block,
            &mut self.powers,
            &mut self.changes,
        );

        // Output frame of the grain's start.
        let start = (k * self.hop as i64) as f64;
        let least = self.least();
        self.exclude(start, None);
        if let Some((moved, part)) = nearest_allowed(range, extent, &mut self.excluded, least) {
            return self.past_an_end(range, moved, part);
        }
        // A sound it would play early that starts less than a grain after a quiet end:
        // the grain may stop short of it in between, where nothing is cut.
        let nominal = |x: i64| (x as f64 - self.anchor) / self.tempo;
        let block = self.block as i64;
        let after_quiet = self.changes.windows(2).position(|w| {
            matches!(w[0].1, Change::Ends(quiet) if quiet <= QUIET)
                && w[1].1 == Change::Starts
                && w[1].0 - w[0].0 > 2 * block
                && start < nominal(w[1].0)
        });
        if let Some(i) = after_quiet {
            let stop = self.changes[i + 1].0 - block;
            self.exclude(start, Some(i + 1));
            if let Some((moved, _)) = nearest_allowed(range, extent, &mut self.excluded, least)
                && moved.1 < stop - block
            {
                self.stop = Some(stop);
                return moved;
            }
        }
        range
    }

    /// The candidates `moved` from `range` within the allowed starts `part`: moved later
    /// to a grain that still holds a short sound (shorter than [`LATE`], a click, say)
    /// late enough, they reach on to where it ends, so that the search may skip it as
    /// well. A second grain holding it a little late would play it twice; a longer
    /// sound only ends a little later that way.
    fn past_an_end(&self, range: (i64, i64), moved: (i64, i64), part: (i64, i64)) -> (i64, i64) {
        if moved.0 <= range.0 {
            return moved;
        }
        let grain = self.grain as i64;
        let short = self.late as i64;
        let past = self
            .changes
            .windows(2)
            .filter_map(|w| match w {
                [(from, Change::Starts), (to, Change::Ends(quiet))] if to - from < short => {
                    Some(to - (grain as f64 * faint(*quiet)).floor() as i64)
                }
                _ => None,
            })
            .filter(|p| (moved.0 + 1..moved.0 + grain).contains(p))
            .min();
        match past {
            Some(past) => (moved.0, moved.1.max(past).min(part.1)),
            None => moved,
        }
    }

    /// Collects in `excluded` the starts of a grain playing from output frame `start` on
    /// that play a sound of `changes` out of time (see [`Self::in_time`]), but for the
    /// start of the sound `skip` (an index into `changes`).
    fn exclude(&mut self, start: f64, skip: Option<usize>) {
        let grain = self.grain as i64;
        // Where input frame `x` plays nominally.
        let nominal = |x: i64| (x as f64 - self.anchor) / self.tempo;
        self.excluded.clear();
        for (i, &(at, change)) in self.changes.iter().enumerate() {
            match change {
                Change::Starts if start < nominal(at) && skip != Some(i) => {
                    // Too early from a grain starting after `latest` (holding the start
                    // later than that) until the sound ends.
                    let held = at as f64 + start - nominal(at);
                    let latest = held.max((at - grain) as f64).floor() as i64;
                    let ends = self.changes[i + 1..]
                        .iter()
                        .find(|c| matches!(c.1, Change::Ends(_)))
                        .map_or(i64::MAX, |c| c.0);
                    self.excluded.push((latest + 1, ends - 1));
                }
                Change::Ends(quiet) if start + grain as f64 > nominal(at) + self.late => {
                    // Too late from a grain reaching into the sound until one starting
                    // at `earliest` (holding the end early enough), or one holding only
                    // the sound's last frames where they stay under what follows them.
                    // Without the latter, grains after the end all start there and play
                    // what follows it early (over a grain length, at 1×).
                    let held = start + at as f64 - nominal(at) - self.late;
                    let head = (grain as f64 * faint(quiet)).floor();
                    let earliest = held.min(at as f64 - head).ceil() as i64;
                    let starts = self.changes[..i]
                        .iter()
                        .rev()
                        .find(|c| c.1 == Change::Starts)
                        .map_or(i64::MIN / 2, |c| c.0);
                    self.excluded.push((starts - grain + 1, earliest - 1));
                }
                _ => {}
            }
        }
    }

    /// Fewest starts the search gets to continue the previous grain where the
    /// placement in time moves its candidates.
    fn least(&self) -> i64 {
        (self.tolerance / 2) as i64
    }

    /// The input start in `from..=to` where the input best continues the previous
    /// grain: the highest normalized cross-correlation of the mono sums, searched at
    /// every 4th start on 4-frame sums, then refined ±3 frames around the best. Ties go
    /// to the start nearest the nominal one, then to the earlier one.
    fn search(&mut self, k: i64, from: i64, to: i64) -> i64 {
        if from == to {
            return from;
        }
        let nominal = self.nominal(k);
        let hop = self.hop;
        let span = (to - from) as usize;
        mono(
            self.input.slice(self.previous + hop as i64, hop + 3),
            &mut self.target,
        );
        mono(self.input.slice(from, span + hop + 3), &mut self.region);

        // Coarse: 4-frame sums at every 4th frame (a low-passed, decimated signal).
        let sum4 = |v: &[f32], i: usize| v[i] + v[i + 1] + v[i + 2] + v[i + 3];
        self.coarse_target.clear();
        self.coarse_target
            .extend((0..hop).step_by(4).map(|i| sum4(&self.target, i)));
        self.coarse.clear();
        self.coarse
            .extend((0..span + hop).step_by(4).map(|i| sum4(&self.region, i)));
        let mut best = (f64::NEG_INFINITY, from);
        for j in 0..=span / 4 {
            let score = similarity(&self.coarse[j..], &self.coarse_target);
            let c = from + 4 * j as i64;
            if better((score, c), best, nominal) {
                best = (score, c);
            }
        }

        // Refined at full rate around the best coarse start.
        let around = best.1;
        let mut best = (f64::NEG_INFINITY, around);
        for c in (around - 3).max(from)..=(around + 3).min(to) {
            let at = (c - from) as usize;
            let score = similarity(&self.region[at..], &self.target[..hop]);
            if better((score, c), best, nominal) {
                best = (score, c);
            }
        }
        best.1
    }
}

/// Where sounds start and end in `frames` (interleaved stereo, the first one input
/// frame `first`), into `out` in order, found within `bounds` only. The level is the
/// power of the mono sum in blocks of `block` frames (aligned on multiples of `block`,
/// so that every grain sees the same blocks), compared with [`CONTEXT`] blocks on
/// either side, so that periodic sounds down to 50 Hz neither start nor end within
/// themselves:
/// - a sound starts with a block above [`FLOOR`] that is [`RISE`] times as loud as the
///   loudest of the blocks before the one before it (a start may straddle two blocks),
///   at the first frame there that is `RISE` times as loud;
/// - it ends where it has died away: once all blocks are `RISE` times quieter than the
///   loudest before, a sound fading out still goes on falling, so it ends with the
///   first block that is no louder than what follows it (the loudest of the second half
///   of the `CONTEXT` blocks after the first quiet one, or `FLOOR`), after the last
///   frame of the block before that is louder than that.
fn changes(
    frames: &[f32],
    first: i64,
    bounds: (i64, i64),
    block: usize,
    powers: &mut Vec<f64>,
    out: &mut Vec<(i64, Change)>,
) {
    out.clear();
    let size = block as i64;
    let from = first.max(bounds.0);
    let until = (first + (frames.len() / 2) as i64).min(bounds.1);
    let (b0, b1) = (
        from.div_euclid(size) + i64::from(from.rem_euclid(size) != 0),
        until.div_euclid(size),
    );
    if b1 - b0 < 2 * CONTEXT as i64 + 3 {
        return;
    }
    let mono = |i: i64| {
        let at = (i - first) as usize * 2;
        (frames[at] as f64 + frames[at + 1] as f64).powi(2)
    };
    let power = |b: i64| (b * size..(b + 1) * size).map(mono).sum::<f64>() / block as f64;
    powers.clear();
    powers.extend((b0..b1).map(power));
    // The loudest of the blocks `[from, to)`.
    let loudest = |from: usize, to: usize| powers[from..to].iter().copied().fold(0.0, f64::max);
    let rises = |j: usize| powers[j] > FLOOR && powers[j] > RISE * loudest(j - 1 - CONTEXT, j - 1);
    let ends = |j: usize| {
        let before = loudest(j - CONTEXT, j);
        before > FLOOR && loudest(j, j + CONTEXT) * RISE < before
    };
    // The block up to which the last end has settled.
    let mut settled = 0;
    for j in CONTEXT + 2..powers.len() - CONTEXT {
        let at = (b0 + j as i64) * size;
        if rises(j) && !rises(j - 1) {
            let level = (RISE * loudest(j - 1 - CONTEXT, j - 1)).max(FLOOR);
            let start = (at - size..at + size)
                .find(|i| mono(*i) > level)
                .unwrap_or(at);
            out.push((start, Change::Starts));
        } else if ends(j) && !ends(j - 1) && j >= settled {
            // What follows the sound, and where it has fallen to that.
            let after = loudest(j + CONTEXT / 2, j + CONTEXT).max(FLOOR);
            let k = (j..=j + CONTEXT / 2)
                .find(|k| powers[*k] <= after)
                .unwrap_or(j);
            let at = (b0 + k as i64) * size;
            let end = (at - size..at)
                .rev()
                .find(|i| mono(*i) > 2.0 * after)
                .map_or(at - size, |i| i + 1);
            out.push((end, Change::Ends(after / loudest(j - CONTEXT, j))));
            settled = k;
        }
    }
    out.sort_by_key(|c| c.0);
}

/// The part of `extent` outside the `excluded` starts (inclusive ranges) nearest to
/// `range`, and `range` moved into it as little as it can: unchanged when it lies
/// within, otherwise only its edge on the excluded side moves, as far as needed, and
/// its other edge only where it would keep fewer than `least` more starts than the
/// moved one (as the part allows; never more than the range had). Returns the range
/// and the part (`None` when nothing is left).
fn nearest_allowed(
    range: (i64, i64),
    extent: (i64, i64),
    excluded: &mut [(i64, i64)],
    least: i64,
) -> Option<((i64, i64), (i64, i64))> {
    excluded.sort_unstable();
    let (from, to) = range;
    // How far a part lies from the range (less is better: an overlap counts negative).
    let distance = |(a, b): (i64, i64)| {
        if b < from {
            from - b
        } else if a > to {
            a - to
        } else {
            -(b.min(to) - a.max(from) + 1)
        }
    };
    let mut best: Option<(i64, i64)> = None;
    let mut consider = |part: (i64, i64)| {
        if best.is_none_or(|b| distance(part) < distance(b)) {
            best = Some(part);
        }
    };
    let mut at = extent.0;
    for &(a, b) in excluded.iter().filter(|(a, b)| a <= b) {
        if a > at {
            consider((at, (a - 1).min(extent.1)));
        }
        at = at.max(b.saturating_add(1));
        if at > extent.1 {
            break;
        }
    }
    if at <= extent.1 {
        consider((at, extent.1));
    }
    let (a, b) = best?;
    let least = least.min(to - from);
    let moved = if from >= a && to <= b {
        range
    } else if from < a {
        (a, to.max(a + least).min(b))
    } else {
        (from.min(b - least).max(a), b)
    };
    Some((moved, (a, b)))
}

/// Mono sums of interleaved stereo `frames`, into `out`.
fn mono(frames: &[f32], out: &mut Vec<f32>) {
    out.clear();
    out.extend(frames.as_chunks::<2>().0.iter().map(|f| f[0] + f[1]));
}

/// Normalized cross-correlation of the start of `candidate` with `target` (the
/// target's own energy is the same for every candidate and left out). Silence scores
/// 0; unreadable values score lowest.
fn similarity(candidate: &[f32], target: &[f32]) -> f64 {
    let (mut product, mut energy) = (0.0f64, 0.0f64);
    for (x, y) in candidate.iter().zip(target) {
        let x = *x as f64;
        product += x * *y as f64;
        energy += x * x;
    }
    let score = if energy > 0.0 {
        product / energy.sqrt()
    } else {
        0.0
    };
    if score.is_nan() {
        f64::NEG_INFINITY
    } else {
        score
    }
}

/// Whether the candidate `(score, start)` beats `best`.
fn better(candidate: (f64, i64), best: (f64, i64), nominal: f64) -> bool {
    if candidate.0 != best.0 {
        return candidate.0 > best.0;
    }
    let distance = |c: i64| (c as f64 - nominal).abs();
    let (d, b) = (distance(candidate.1), distance(best.1));
    d < b || (d == b && candidate.1 < best.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// An interleaved stereo sine at amplitude 0.5.
    fn tone(frequency: f64, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let s = (0.5 * (std::f64::consts::TAU * frequency * i as f64 / RATE as f64).sin())
                    as f32;
                [s, s * 0.5]
            })
            .collect()
    }

    /// A reader over `input` (frames from `first` on) that panics when asked for a
    /// frame outside `bounds`.
    fn reader(input: &[f32], first: i64, bounds: (i64, i64)) -> impl FnMut(&mut [f32]) + '_ {
        let mut next = first;
        move |out: &mut [f32]| {
            let frames = (out.len() / 2) as i64;
            assert!(
                next >= bounds.0 && next + frames <= bounds.1,
                "read {next}..{} outside {bounds:?}",
                next + frames
            );
            let at = next as usize * 2;
            out.copy_from_slice(&input[at..at + out.len()]);
            next += frames;
        }
    }

    /// `frames` output frames of `input` at `tempo` from output frame 0, pulled `pull`
    /// frames at a time.
    fn stretch(input: &[f32], tempo: f64, frames: usize, pull: usize) -> Vec<f32> {
        stretch_placed(input, tempo, frames, pull, true)
    }

    /// The same, with the grains placed in time or not (`in_time`, below 0.5×).
    fn stretch_placed(
        input: &[f32],
        tempo: f64,
        frames: usize,
        pull: usize,
        in_time: bool,
    ) -> Vec<f32> {
        let bounds = (0, (input.len() / 2) as i64);
        let mut wsola = Wsola::new(RATE, tempo, 0.0, bounds, 0);
        wsola.in_time &= in_time;
        let mut read = reader(input, wsola.first_input(), bounds);
        let mut out = vec![0.0f32; frames * 2];
        for chunk in out.chunks_mut(pull * 2) {
            wsola.process(chunk, &mut read);
        }
        out
    }

    /// Amplitude of `frequency` in the left channel of `samples` (a whole number of its
    /// periods, or many).
    fn amplitude(samples: &[f32], frequency: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, s) in samples.iter().step_by(2).enumerate() {
            let phase = std::f64::consts::TAU * frequency * i as f64 / RATE as f64;
            re += *s as f64 * phase.cos();
            im += *s as f64 * phase.sin();
        }
        2.0 * (re * re + im * im).sqrt() / (samples.len() / 2) as f64
    }

    /// A deterministic white noise in `[-1, 1)`.
    fn noise(seed: u64) -> impl FnMut() -> f64 {
        let mut state = seed;
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 52) as f64 - 1.0
        }
    }

    /// Frequency of the left channel from its rising zero crossings (interpolated).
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

    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    #[test]
    fn grains_grow_at_the_extremes() {
        assert_eq!(grain_size(0.25, RATE), (2_400, 576));
        assert_eq!(grain_size(1.0, RATE), (1_920, 480));
        assert_eq!(grain_size(2.0, RATE), (1_920, 480));
        assert_eq!(grain_size(3.0, RATE), (2_880, 720));
        assert_eq!(grain_size(4.0, RATE), (3_840, 960));
        assert_eq!(grain_size(10.0, RATE), (3_840, 960));
        // Even at odd rates, so that two half grains add up to one.
        assert_eq!(grain_size(1.0, 44_100).0 % 2, 0);
        assert_eq!(grain_size(2.7, 44_100).0 % 2, 0);
    }

    #[test]
    fn tempo_one_reproduces_the_input() {
        let input = tone(440.0, 48_000);
        let out = stretch(&input, 1.0, 40_000, 480);
        let error = out
            .iter()
            .zip(&input)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(error < 1e-5, "differs by {error}");
    }

    #[test]
    fn tones_keep_their_frequency_and_level() {
        let input = tone(440.0, 4 * 48_000);
        for tempo in [0.25, 0.5, 2.0, 4.0] {
            let frames = (input.len() as f64 / 2.0 / tempo).min(96_000.0) as usize - 4_800;
            let out = stretch(&input, tempo, frames, 480);
            let body = &out[4_800 * 2..];
            let f = frequency(body);
            assert!((f / 440.0 - 1.0).abs() < 0.01, "{tempo}×: {f} Hz");
            let level = 20.0 * (rms(body) / rms(&input)).log10();
            assert!(level.abs() < 0.5, "{tempo}×: {level} dB");
        }
    }

    #[test]
    fn the_input_runs_out_at_the_nominal_time() {
        // One second of tone, then silence: the output falls silent after 1 s / tempo,
        // give or take a hop.
        let mut input = tone(440.0, 48_000);
        input.resize(10 * 48_000 * 2, 0.0);
        for tempo in [0.5, 2.0, 4.0] {
            let nominal = 48_000.0 / tempo;
            let frames = (nominal * 1.5) as usize;
            let out = stretch(&input, tempo, frames, 480);
            let wsola = Wsola::new(RATE, tempo, 0.0, (0, 1), 0);
            let hop = (wsola.grain() / 2) as f64;
            // The last 10 ms window still at half the tone's level or more.
            let window = 480;
            let end = (0..frames / window)
                .rev()
                .find(|w| {
                    rms(&out[w * window * 2..(w + 1) * window * 2]) > 0.5 * rms(&input[..96_000])
                })
                .map(|w| ((w + 1) * window) as f64)
                .unwrap();
            assert!(
                (end - nominal).abs() <= hop + window as f64,
                "{tempo}×: ends at {end} instead of {nominal}"
            );
        }
    }

    #[test]
    fn output_does_not_depend_on_the_pull_size() {
        let input = tone(330.0, 3 * 48_000);
        for tempo in [0.3, 1.7, 5.0] {
            let frames = (2.5 * 48_000.0 / tempo) as usize;
            let reference = stretch(&input, tempo, frames, 480);
            for pull in [1, 4_096, 1_013] {
                assert_eq!(
                    stretch(&input, tempo, frames, pull),
                    reference,
                    "{tempo}× pulled {pull} at a time"
                );
            }
        }
    }

    #[test]
    fn reads_stay_inside_the_bounds() {
        let input = tone(440.0, 4 * 48_000);
        for tempo in [0.1, 0.5, 2.0, 10.0] {
            // A clip of one second from 1.0 s, its output started at the clip start
            // and half way through.
            let bounds = (48_000, 96_000);
            let length = (48_000.0 / tempo) as i64;
            for start in [0, length / 2] {
                let mut wsola = Wsola::new(RATE, tempo, 48_000.0, bounds, start);
                assert!(wsola.first_input() >= bounds.0);
                let mut read = reader(&input, wsola.first_input(), bounds);
                let mut out = vec![0.0f32; (length - start) as usize * 2];
                wsola.process(&mut out, &mut read);
                assert!(rms(&out) > 0.1, "{tempo}× from {start}");
            }
        }
        // A clip shorter than a grain reads no more than it has either.
        let mut wsola = Wsola::new(RATE, 2.0, 1_000.0, (1_000, 1_500), 0);
        let mut read = reader(&input, wsola.first_input(), (1_000, 1_500));
        let mut out = vec![0.0f32; 250 * 2];
        wsola.process(&mut out, &mut read);
    }

    #[test]
    fn slowed_down_sounds_start_and_end_in_time() {
        // 50 ms bursts of 1 kHz every 0.4973 s (no whole number of hops, so that they
        // meet the grains at every phase). Slowed down below 0.5×, each stretch of
        // input plays in up to ten grains; a burst still starts where it belongs, give or
        // take a few milliseconds, and ends within 20 ms of its time, not up to a tenth
        // of a second early and late.
        let (spacing, length) = (0.4973, 0.05);
        let input: Vec<f32> = (0..8 * RATE as usize)
            .flat_map(|i| {
                let t = i as f64 / RATE as f64;
                let into = (t - 0.1).rem_euclid(spacing);
                let s = if t >= 0.1 && into < length {
                    (0.5 * (std::f64::consts::TAU * 1_000.0 * t).sin()) as f32
                } else {
                    0.0
                };
                [s, s]
            })
            .collect();
        for tempo in [0.1, 0.25] {
            let frames = (7.5 / tempo * RATE as f64) as usize;
            let out = stretch(&input, tempo, frames.min(60 * RATE as usize), 4_800);
            let heard = |i: usize| out[i * 2].abs() > 0.25;
            let (mut onsets, mut ends) = (Vec::new(), Vec::new());
            for k in 0.. {
                let expected = (0.1 + spacing * k as f64) / tempo;
                let half = spacing / tempo / 2.0;
                let to = ((expected + half) * RATE as f64) as usize;
                if to > out.len() / 2 {
                    break;
                }
                let from = ((expected - half) * RATE as f64) as usize;
                let first = (from..to).find(|i| heard(*i)).unwrap();
                let last = (from..to).rev().find(|i| heard(*i)).unwrap();
                onsets.push(first as f64 / RATE as f64 - expected);
                ends.push(last as f64 / RATE as f64 - (expected + length / tempo));
            }
            assert!(onsets.len() >= 6, "{tempo}×: {} bursts", onsets.len());
            for (what, errors, bound) in [("onset", &onsets, 0.005), ("end", &ends, 0.02)] {
                let worst = errors.iter().fold(0.0f64, |m, e| m.max(e.abs()));
                let mean = errors.iter().sum::<f64>() / errors.len() as f64;
                assert!(
                    worst < bound && mean.abs() < bound / 2.0,
                    "{tempo}×: {what}s off by {:.1} ms on average, {:.1} ms at most",
                    mean * 1e3,
                    worst * 1e3
                );
            }
        }
    }

    #[test]
    fn slowed_down_sounds_leave_the_background_alone() {
        // Sounds over a steady background: 50 ms bursts of 1 kHz over a 3 kHz tone at a
        // fifth of their level, and footsteps (noise decaying within some 6 ms) on room
        // noise 26 dB below them. Keeping the sounds in time must not take the
        // background with them: outside the sounds (give or take 20 ms), every
        // millisecond of the output stays within 6 dB of the background, without a gap
        // and without an early or late copy of a sound. (Grains of noise do not align,
        // and a millisecond only estimates its level: there 10 dB below is still no gap.)
        let (spacing, first) = (0.4973, 0.1);
        let tau = std::f64::consts::TAU;
        let mut white = noise(0x2545_f491_4f6c_dd1d);
        let into = |t: f64| (t - first).rem_euclid(spacing);
        let bursts: Vec<f32> = (0..8 * RATE as usize)
            .flat_map(|i| {
                let t = i as f64 / RATE as f64;
                let burst = if t >= first && into(t) < 0.05 {
                    0.5 * (tau * 1_000.0 * t).sin()
                } else {
                    0.0
                };
                let s = (burst + 0.1 * (tau * 3_000.0 * t).sin()) as f32;
                [s, s]
            })
            .collect();
        let steps: Vec<f32> = (0..8 * RATE as usize)
            .flat_map(|i| {
                let t = i as f64 / RATE as f64;
                let room = 0.03 * 3f64.sqrt() * white();
                let step = if t >= first && into(t) < 0.03 {
                    0.6 * (-into(t) / 0.006).exp() * white()
                } else {
                    0.0
                };
                let s = (room + step) as f32;
                [s, s]
            })
            .collect();
        let mut off = Vec::new();
        for (name, input, length, background, floor) in [
            ("bursts", &bursts, 0.05, 0.1 / 2f64.sqrt(), -6.0),
            ("footsteps", &steps, 0.03, 0.03, -10.0),
        ] {
            for tempo in [0.1f64, 0.25, 0.4] {
                let frames = ((7.5 / tempo).min(40.0) * RATE as f64) as usize;
                let out = stretch(input, tempo, frames, 4_800);
                let window = RATE as usize / 1_000;
                let (mut low, mut high) = (0.0f64, 0.0f64);
                for w in RATE as usize / window..frames / window {
                    let t = (w * window) as f64 / RATE as f64;
                    // The nominal span of the nearest sound, widened by 20 ms.
                    let k = ((t * tempo - first) / spacing).round().max(0.0);
                    let onset = (first + k * spacing) / tempo;
                    if t + 0.021 > onset && t < onset + length / tempo + 0.02 {
                        continue;
                    }
                    let level = rms(&out[w * window * 2..(w + 1) * window * 2]) / background;
                    low = low.min(20.0 * level.log10());
                    high = high.max(20.0 * level.log10());
                }
                if low <= floor || high >= 6.0 {
                    off.push(format!("{name} at {tempo}×: {low:.1} to {high:.1} dB"));
                }
            }
        }
        assert!(
            off.is_empty(),
            "the background between the sounds ranges {off:?}"
        );
    }

    #[test]
    fn slowed_down_clicks_play_once() {
        // Clicks (1 ms of 4 kHz under a Hann window) every 100 ms. Below 0.5×, a click
        // comes out once: no second grain holds it a little late (in the 50 ms around
        // each, only one run of samples above a tenth of the loudest, 2 ms apart).
        let length = RATE as usize / 1_000;
        let input: Vec<f32> = (0..3 * RATE as usize)
            .flat_map(|i| {
                let at = (i + RATE as usize / 20) % (RATE as usize / 10);
                let s = if at < length && i >= RATE as usize / 20 {
                    let w = 0.5 - 0.5 * (std::f64::consts::TAU * at as f64 / length as f64).cos();
                    0.8 * w * (std::f64::consts::TAU * 4_000.0 * i as f64 / RATE as f64).sin()
                } else {
                    0.0
                };
                [s as f32, s as f32]
            })
            .collect();
        for tempo in [0.1f64, 0.25, 0.4] {
            let frames = (2.8 / tempo * RATE as f64) as usize;
            let out = stretch(&input, tempo, frames, 4_800);
            for k in 2..27 {
                let centre = (0.05 + 0.1 * k as f64) / tempo;
                let from = ((centre - 0.025) * RATE as f64) as usize;
                let to = ((centre + 0.025) * RATE as f64) as usize;
                let window: Vec<f32> = (from..to).map(|i| out[i * 2].abs()).collect();
                let peak = window.iter().fold(0.0f32, |m, s| m.max(*s));
                let loud: Vec<usize> = (0..window.len())
                    .filter(|i| window[*i] > 0.1 * peak)
                    .collect();
                let copies = 1 + loud
                    .windows(2)
                    .filter(|w| w[1] - w[0] > RATE as usize / 500)
                    .count();
                assert_eq!(copies, 1, "{tempo}×, click {k}");
            }
        }
    }

    #[test]
    fn what_follows_a_sound_comes_no_earlier_for_its_end_in_time() {
        // 50 ms bursts of 1 kHz over a tone at a fifth of their level whose pitch steps
        // from 600 to 800 Hz 20 or 35 ms after each burst (and back 200 ms later).
        // Keeping a burst's end in time moves the grains after it later in the input,
        // but what follows must not come much earlier for that than without placing the
        // grains at all: the old pitch is last heard at most 25 ms earlier, on average.
        // (A whole grain after the end holds no more than the burst's last 5 ms, at its
        // very start: right after the end it plays up to 45 ms of what follows at 1×.
        // Grains drifting on beyond that made it 110 ms at 0.1×.)
        let (spacing, first, length) = (0.4973, 0.1, 0.05);
        let tau = std::f64::consts::TAU;
        for after in [0.02, 0.035] {
            let input: Vec<f32> = (0..20 * RATE as usize)
                .flat_map(|i| {
                    let t = i as f64 / RATE as f64;
                    let into = (t - first).rem_euclid(spacing);
                    let burst = if t >= first && into < length {
                        0.5 * (tau * 1_000.0 * t).sin()
                    } else {
                        0.0
                    };
                    let high = t >= first && (length + after..length + after + 0.2).contains(&into);
                    let pitch = if high { 800.0 } else { 600.0 };
                    let s = (burst + 0.1 * (tau * pitch * t).sin()) as f32;
                    [s, s]
                })
                .collect();
            for tempo in [0.1f64, 0.25, 0.4] {
                let frames = ((15.0 / tempo).min(40.0) * RATE as f64) as usize;
                // When the old pitch is last heard (10 ms windows, half its level), on
                // average, relative to the step's time.
                let last_heard = |in_time: bool| {
                    let out = stretch_placed(&input, tempo, frames, 4_800, in_time);
                    let window = RATE as usize / 100;
                    let at = |t: f64| (t / tempo * RATE as f64) as usize / window;
                    let mut offsets = Vec::new();
                    for k in 1.. {
                        let step = first + spacing * k as f64 + length + after;
                        let (from, to) = (at(step - 0.06), at(step + 0.06));
                        if (to + 1) * window >= frames {
                            break;
                        }
                        let heard = |j: usize| {
                            amplitude(&out[j * window * 2..(j + 1) * window * 2], 600.0) > 0.05
                        };
                        if let Some(j) = (from..to).rev().find(|j| heard(*j)) {
                            offsets.push(((j + 1) * window) as f64 / RATE as f64 - step / tempo);
                        }
                    }
                    assert!(offsets.len() >= 5, "{tempo}×: {} steps", offsets.len());
                    offsets.iter().sum::<f64>() / offsets.len() as f64
                };
                let (placed, unplaced) = (last_heard(true), last_heard(false));
                assert!(
                    placed > unplaced - 0.025,
                    "{tempo}×, a step {:.0} ms after the bursts: the old pitch is last heard \
                     {:.0} ms from the step, without placing the grains {:.0} ms",
                    after * 1e3,
                    placed * 1e3,
                    unplaced * 1e3
                );
            }
        }
    }

    /// Speech-like syllables, `seconds` long (mono): a voice of 100 to 220 Hz with ten
    /// harmonics, swaying a little, at different levels, its attacks taking 3 to 15 ms,
    /// fading out over its last 30 ms, some after a plosive (a burst of noise), with gaps
    /// of 15 to 120 ms, over noise about 50 dB under it.
    fn syllables(seconds: f64, seed: u64) -> Vec<f64> {
        let tau = std::f64::consts::TAU;
        let rate = RATE as f64;
        let mut white = noise(seed);
        let mut next = noise(seed ^ 0x5555);
        let mut uniform = move || 0.5 * next() + 0.5;
        let mut v: Vec<f64> = (0..(seconds * rate) as usize)
            .map(|_| 0.002 * white())
            .collect();
        let mut t = 0.1;
        while t < seconds - 0.6 {
            let length = 0.08 + 0.17 * uniform();
            let gap = 0.015 + 0.105 * uniform();
            let f0 = 100.0 + 120.0 * uniform();
            let attack = 0.003 + 0.012 * uniform();
            let plosive = uniform() < 0.3;
            let level = 0.15 + 0.2 * uniform();
            let start = (t * rate) as usize;
            if plosive {
                for i in 0..(0.008 * rate) as usize {
                    v[start + i] += 0.4 * white() * (-(i as f64) / (0.002 * rate)).exp();
                }
            }
            let voiced = start + if plosive { (0.01 * rate) as usize } else { 0 };
            let mut phase = 0.0;
            for i in 0..(length * rate) as usize {
                let into = i as f64 / rate;
                let envelope = (into / attack).min(1.0) * ((length - into) / 0.03).clamp(0.0, 1.0);
                phase += tau * f0 * (1.0 + 0.05 * (tau * 5.0 * into).sin()) / rate;
                let s: f64 = (1..=10).map(|h| (h as f64 * phase).sin() / h as f64).sum();
                v[voiced + i] += level * envelope * s * 0.5;
            }
            t += length + gap + if plosive { 0.01 } else { 0.0 };
        }
        v
    }

    #[test]
    fn slowed_down_speech_keeps_its_syllables_whole() {
        // Placing the grains in time must not cut a syllable short where it still
        // sounds, fading out: where the input sounds everywhere within 5 ms of what a
        // 10 ms window of the output plays nominally, the window is never 12 dB under
        // the quietest millisecond there more often than without placing the grains.
        for seed in [7, 99] {
            let mono = syllables(6.2, seed);
            let input: Vec<f32> = mono.iter().flat_map(|s| [*s as f32, *s as f32]).collect();
            let ms = RATE as usize / 1_000;
            let levels: Vec<f64> = mono
                .chunks(ms)
                .map(|c| (c.iter().map(|s| s * s).sum::<f64>() / c.len() as f64).sqrt())
                .collect();
            for tempo in [0.1f64, 0.25, 0.45] {
                let frames = ((6.0 / tempo).min(40.0) * RATE as f64) as usize;
                let holes = |in_time: bool| {
                    let out = stretch_placed(&input, tempo, frames, 4_800, in_time);
                    let window = RATE as usize / 100;
                    (10..frames / window - 1)
                        .filter(|k| {
                            let x = (*k as f64 + 0.5) * window as f64 / RATE as f64 * tempo;
                            let c = (x * 1_000.0) as usize;
                            let around = &levels[c.saturating_sub(5)..(c + 6).min(levels.len())];
                            let quietest = around.iter().copied().fold(f64::MAX, f64::min);
                            let level = rms(&out[k * window * 2..(k + 1) * window * 2]);
                            quietest > 0.01 && level < quietest / 4.0
                        })
                        .count()
                };
                let (placed, unplaced) = (holes(true), holes(false));
                assert!(
                    placed <= unplaced,
                    "seed {seed} at {tempo}×: {placed} windows cut short, {unplaced} without \
                     placing the grains"
                );
            }
        }
    }

    #[test]
    fn sounds_close_together_both_keep_their_time() {
        // Two 50 ms tones (1 and 1.5 kHz) with silence of 25 to 40 ms between them,
        // every 0.4973 s. Slowed down, no whole grain fits between them, so a grain that
        // would play the second one early stops short of it in the silence: the first
        // still ends in time, and the second starts in time, not a tenth of a second
        // early.
        let (spacing, first, length) = (0.4973, 0.1, 0.05);
        let tau = std::f64::consts::TAU;
        for gap in [0.025, 0.03, 0.04] {
            let input: Vec<f32> = (0..8 * RATE as usize)
                .flat_map(|i| {
                    let t = i as f64 / RATE as f64;
                    let into = (t - first).rem_euclid(spacing);
                    let s = if t < first {
                        0.0
                    } else if into < length {
                        0.5 * (tau * 1_000.0 * t).sin()
                    } else if (length + gap..2.0 * length + gap).contains(&into) {
                        0.5 * (tau * 1_500.0 * t).sin()
                    } else {
                        0.0
                    };
                    [s as f32, s as f32]
                })
                .collect();
            for tempo in [0.1f64, 0.25, 0.4] {
                let frames = ((7.5 / tempo).min(40.0) * RATE as f64) as usize;
                let out = stretch(&input, tempo, frames, 4_800);
                // 2 ms windows where a tone is heard at half its level or more.
                let window = RATE as usize / 500;
                let (mut ends, mut onsets) = (Vec::new(), Vec::new());
                for k in 1.. {
                    let base = first + spacing * k as f64;
                    let at = |t: f64| (t / tempo * RATE as f64) as usize / window;
                    let (from, to) = (at(base - 0.1), at(base + 0.3));
                    if (to + 1) * window >= frames {
                        break;
                    }
                    let heard = |j: &usize, f: f64| {
                        amplitude(&out[j * window * 2..(j + 1) * window * 2], f) > 0.25
                    };
                    let time = |j: usize| (j * window) as f64 / RATE as f64;
                    let last = (from..to).rev().find(|j| heard(j, 1_000.0)).unwrap();
                    ends.push(time(last + 1) - (base + length) / tempo);
                    let onset = (from..to).find(|j| heard(j, 1_500.0)).unwrap();
                    onsets.push(time(onset) - (base + length + gap) / tempo);
                }
                assert!(onsets.len() >= 6, "{tempo}×: {} pairs", onsets.len());
                // Ends within about 20 ms, as anywhere (see the module doc); starts within
                // a few milliseconds.
                for (what, errors, bounds, mean_bound) in [
                    ("the first one ends", &ends, (-0.025, 0.025), 0.02),
                    ("the second one starts", &onsets, (-0.002, 0.015), 0.005),
                ] {
                    let (low, high) = errors
                        .iter()
                        .fold((f64::MAX, f64::MIN), |(l, h), e| (l.min(*e), h.max(*e)));
                    let mean = errors.iter().sum::<f64>() / errors.len() as f64;
                    assert!(
                        low > bounds.0 && high < bounds.1 && mean.abs() < mean_bound,
                        "{tempo}×, {:.0} ms apart: {what} {:.1} ms off on average, {:.1} to \
                         {:.1} ms",
                        gap * 1e3,
                        mean * 1e3,
                        low * 1e3,
                        high * 1e3
                    );
                }
            }
        }
    }

    #[test]
    fn sounds_start_and_end_where_the_level_jumps() {
        // A 50 ms burst of 1 kHz over a 60 Hz hum (whose level swings within every
        // millisecond, but not over 20 ms): it starts and ends to the frame, and the hum
        // neither starts nor ends anywhere.
        let (start, end) = (30_000usize, 32_400usize);
        let input: Vec<f32> = (0..60_000)
            .flat_map(|i| {
                let t = i as f64 / RATE as f64;
                let hum = 0.1 * (std::f64::consts::TAU * 60.0 * t).sin();
                let burst = if (start..end).contains(&i) {
                    0.8 * (std::f64::consts::TAU * 1_000.0 * t).sin()
                } else {
                    0.0
                };
                [(hum + burst) as f32, (hum + burst) as f32]
            })
            .collect();
        let (mut powers, mut found) = (Vec::new(), Vec::new());
        // Read from frame 7 on, within bounds that leave out the first 100 frames.
        changes(&input[14..], 7, (100, 60_000), 48, &mut powers, &mut found);
        assert_eq!(found.len(), 2, "{found:?}");
        let (at, change) = found[0];
        assert!(
            change == Change::Starts && (0..=5).contains(&(at - start as i64)),
            "{found:?}"
        );
        let (at, change) = found[1];
        assert!(
            matches!(change, Change::Ends(quiet) if quiet < 0.1)
                && (0..=5).contains(&(end as i64 - at)),
            "{found:?}"
        );
    }

    #[test]
    fn sounds_fading_out_end_where_they_have_died_away() {
        // A 1 kHz tone held for 50 ms, then fading out linearly over 30 ms, over silence,
        // a 60 Hz hum and noise 40 dB under it. Ten times quieter than before (about
        // two thirds into the fade), it still sounds: it ends where it has fallen to
        // what follows it.
        let (start, fade, end) = (30_000usize, 32_400usize, 33_840usize);
        let mut white = noise(0x2545_f491_4f6c_dd1d);
        for (what, background) in [("silence", 0.0), ("hum", 0.05), ("noise", 0.005)] {
            let input: Vec<f32> = (0..60_000)
                .flat_map(|i| {
                    let t = i as f64 / RATE as f64;
                    let level = if (start..fade).contains(&i) {
                        0.5
                    } else if (fade..end).contains(&i) {
                        0.5 * (end - i) as f64 / (end - fade) as f64
                    } else {
                        0.0
                    };
                    let under = match what {
                        "hum" => background * (std::f64::consts::TAU * 60.0 * t).sin(),
                        _ => background * white(),
                    };
                    let s = (level * (std::f64::consts::TAU * 1_000.0 * t).sin() + under) as f32;
                    [s, s]
                })
                .collect();
            let (mut powers, mut found) = (Vec::new(), Vec::new());
            changes(&input, 0, (0, 60_000), 48, &mut powers, &mut found);
            let ends: Vec<i64> = found
                .iter()
                .filter(|c| matches!(c.1, Change::Ends(_)))
                .map(|c| c.0)
                .collect();
            // Within its last 5 ms (where it is about as loud as the hum), not 9 ms before
            // its end, where it is ten times quieter than before.
            assert!(
                ends.len() == 1 && (end as i64 - 240..=end as i64).contains(&ends[0]),
                "over {what}: {found:?}, the fade from {fade} to {end}"
            );
        }
    }

    #[test]
    fn excluded_starts_move_the_candidates_as_little_as_they_can() {
        let allowed = |range, excluded: &mut [(i64, i64)]| {
            nearest_allowed(range, (50, 200), excluded, 6).map_or(range, |m| m.0)
        };
        // Nothing excluded, or not the candidates: they stay.
        assert_eq!(allowed((100, 124), &mut []), (100, 124));
        assert_eq!(allowed((100, 124), &mut [(130, 300)]), (100, 124));
        // The later ones excluded: only those go.
        assert_eq!(allowed((100, 124), &mut [(110, 300)]), (100, 109));
        assert_eq!(allowed((100, 124), &mut [(i64::MIN / 2, 110)]), (111, 124));
        // All of them: to the nearer side that is left, within the extent, keeping a
        // few starts to choose from (as many as there are).
        assert_eq!(allowed((100, 124), &mut [(140, 300), (60, 139)]), (53, 59));
        assert_eq!(allowed((100, 124), &mut [(140, 300), (57, 139)]), (50, 56));
        assert_eq!(allowed((100, 124), &mut [(i64::MIN / 2, 130)]), (131, 137));
        // Nothing left: they stay.
        assert_eq!(allowed((100, 124), &mut [(0, 300)]), (100, 124));
        // A single start.
        assert_eq!(allowed((100, 100), &mut [(90, 150)]), (89, 89));
    }

    #[test]
    fn the_first_grain_starts_with_the_first_sample() {
        let input = tone(440.0, 4 * 48_000);
        for tempo in [0.25, 0.5, 2.0, 4.0, 10.0] {
            let anchor = 12_345;
            let mut wsola = Wsola::new(RATE, tempo, anchor as f64, (anchor, 4 * 48_000), 0);
            assert_eq!(wsola.first_input(), anchor);
            let mut read = reader(&input, anchor, (anchor, 4 * 48_000));
            let half = wsola.grain() / 2;
            let mut out = vec![0.0f32; half * 2];
            wsola.process(&mut out, &mut read);
            let at = anchor as usize * 2;
            assert_eq!(out[..], input[at..at + half * 2], "{tempo}×");
        }
    }
}
