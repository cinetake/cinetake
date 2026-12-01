//! Band-limited resampling at arbitrary positions (pitch changes and tape-like speed
//! changes).
//!
//! A polyphase windowed sinc: a Kaiser window (β = 8.6) over 16 zero crossings per
//! side, widened by the ratio when speeding up so that the cut-off follows the new
//! Nyquist frequency (no aliasing, however fast). The kernel is tabulated at
//! [`PHASES`] positions per input frame; values in between are interpolated linearly.
//!
//! Every widened kernel is the kernel at ratio 1 stretched in time, so the tables are
//! read off one finely sampled prototype (a fraction of a millisecond even at ratio
//! 20), and they are shared: a voice rebuilt for a ratio used before (a pitch slider
//! dragged back and forth) does not compute its table again.

use std::sync::{Arc, Mutex, OnceLock};

/// Kernel table rows per input frame.
const PHASES: usize = 512;
/// Input frames the kernel reaches on each side at ratio 1 or below.
const ZERO_CROSSINGS: f64 = 16.0;
/// Shape of the Kaiser window (≈ 86 dB stop band).
const KAISER_BETA: f64 = 8.6;
/// Cut-off as a fraction of the lower of the two Nyquist frequencies: the gap to
/// Nyquist is the filter's transition band.
const CUTOFF: f64 = 0.94;
/// Samples of the prototype kernel per input frame (interpolated linearly: errors
/// below 1e-7, under the `f32` precision of the tables).
const PROTOTYPE_STEPS: usize = 4096;
/// Bytes of kernel tables kept for reuse (the one for ratio 20 has 1.3 MB).
const KEPT_TABLE_BYTES: usize = 32 << 20;

/// Reads a stream at positions `ratio` input frames apart, low-passed so that the
/// result never aliases.
pub struct SincResampler {
    ratio: f64,
    /// Taps on each side of a position.
    half: usize,
    /// `PHASES + 1` rows of `2 · half` taps; row `p` holds the weights of input frames
    /// `i − half + 1 ..= i + half` for position `i + p / PHASES`.
    table: Arc<[f32]>,
}

impl SincResampler {
    /// A resampler reading `ratio` input frames per output frame (> 0).
    pub fn new(ratio: f64) -> Self {
        let stretch = ratio.max(1.0);
        let half = (ZERO_CROSSINGS * stretch).ceil() as usize;
        Self {
            ratio,
            half,
            table: kernel(stretch, half),
        }
    }

    /// Input frames per output frame.
    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// Input frames each output frame reads on either side: frames
    /// `i − reach + 1 ..= i + reach` around position `i + frac`.
    pub fn reach(&self) -> usize {
        self.half
    }

    /// The value at `i + frac` (`frac` in `0..1`), with `frames` holding the
    /// `2 · reach()` interleaved stereo frames `i − reach + 1 ..= i + reach`.
    pub fn interpolate(&self, frames: &[f32], frac: f64) -> [f32; 2] {
        let taps = 2 * self.half;
        debug_assert_eq!(frames.len(), taps * 2);
        let phase = frac.clamp(0.0, 1.0) * PHASES as f64;
        let p = (phase as usize).min(PHASES - 1);
        let r = (phase - p as f64) as f32;
        let (row, next) = (
            &self.table[p * taps..][..taps],
            &self.table[(p + 1) * taps..][..taps],
        );
        let (mut left, mut right) = (0.0f32, 0.0f32);
        for ((a, b), frame) in row.iter().zip(next).zip(frames.as_chunks::<2>().0) {
            let weight = a + r * (b - a);
            left += weight * frame[0];
            right += weight * frame[1];
        }
        [left, right]
    }

    /// Whether both use the same kernel table (not a copy of it).
    #[cfg(test)]
    fn shares_table_with(&self, other: &Self) -> bool {
        std::ptr::eq(self.table.as_ptr(), other.table.as_ptr())
    }
}

/// The kernel table widened by `stretch` (≥ 1) to `half` taps on each side: kept from
/// an earlier resampler, or computed and kept (the least recently used go first).
fn kernel(stretch: f64, half: usize) -> Arc<[f32]> {
    static KEPT: Mutex<Vec<(u64, Arc<[f32]>)>> = Mutex::new(Vec::new());
    let kept = || KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let key = stretch.to_bits();
    {
        let mut tables = kept();
        if let Some(i) = tables.iter().position(|(k, _)| *k == key) {
            let entry = tables.remove(i);
            let table = entry.1.clone();
            tables.push(entry);
            return table;
        }
    }
    // Computed without the lock, so that other voices are not held up meanwhile.
    let table: Arc<[f32]> = kernel_table(stretch, half).into();
    let mut tables = kept();
    if !tables.iter().any(|(k, _)| *k == key) {
        tables.push((key, table.clone()));
    }
    let bytes =
        |tables: &[(u64, Arc<[f32]>)]| -> usize { tables.iter().map(|(_, t)| t.len() * 4).sum() };
    while tables.len() > 1 && bytes(&tables) > KEPT_TABLE_BYTES {
        tables.remove(0);
    }
    table
}

/// The kernel at ratio 1 from distance 0 to [`ZERO_CROSSINGS`] input frames, at
/// [`PROTOTYPE_STEPS`] points per frame (it is symmetric).
fn prototype() -> &'static [f64] {
    static PROTOTYPE: OnceLock<Vec<f64>> = OnceLock::new();
    PROTOTYPE.get_or_init(|| {
        let window_norm = bessel_i0(KAISER_BETA);
        let points = ZERO_CROSSINGS as usize * PROTOTYPE_STEPS;
        (0..=points)
            .map(|k| {
                let d = k as f64 / PROTOTYPE_STEPS as f64;
                let u = d / ZERO_CROSSINGS;
                let window = if u >= 1.0 {
                    0.0
                } else {
                    bessel_i0(KAISER_BETA * (1.0 - u * u).sqrt()) / window_norm
                };
                CUTOFF * sinc(CUTOFF * d) * window
            })
            .collect()
    })
}

/// Computes a kernel table (see [`SincResampler`]'s `table`).
fn kernel_table(stretch: f64, half: usize) -> Vec<f32> {
    let taps = 2 * half;
    // Widened by `stretch`, the kernel reads the prototype at `distance / stretch`: its
    // cut-off follows the output's Nyquist frequency. (Its scale drops out where each
    // row is normalized below.) Weight of the input frame `j / PHASES` frames away
    // from the position, for each distance once:
    let prototype = prototype();
    let weights: Vec<f64> = (0..=half * PHASES)
        .map(|j| {
            let x = j as f64 / (PHASES as f64 * stretch) * PROTOTYPE_STEPS as f64;
            let k = x as usize;
            match (prototype.get(k), prototype.get(k + 1)) {
                (Some(a), Some(b)) => a + (x - k as f64) * (b - a),
                // At or beyond the window's end.
                _ => 0.0,
            }
        })
        .collect();
    let mut table = vec![0.0f32; (PHASES + 1) * taps];
    let mut row = vec![0.0f64; taps];
    for (p, out) in table.chunks_exact_mut(taps).enumerate() {
        for (t, weight) in row.iter_mut().enumerate() {
            // Input frame `i − half + 1 + t` lies `p / PHASES + half − 1 − t` frames
            // from position `i + p / PHASES`.
            let j = (p + PHASES * half) as i64 - (PHASES * (t + 1)) as i64;
            *weight = weights[j.unsigned_abs() as usize];
        }
        // Each row adds up to one: constant levels pass unchanged at every phase.
        let sum: f64 = row.iter().sum();
        for (o, w) in out.iter_mut().zip(&row) {
            *o = (w / sum) as f32;
        }
    }
    table
}

/// `sin(πx) / (πx)`.
fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

/// Modified Bessel function of the first kind, order 0 (for the Kaiser window).
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    let half = x / 2.0;
    loop {
        term *= (half / k) * (half / k);
        sum += term;
        if term < sum * 1e-16 {
            return sum;
        }
        k += 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// A mono sine at amplitude 0.5.
    fn sine(frequency: f64, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| (0.5 * (std::f64::consts::TAU * frequency * i as f64 / RATE).sin()) as f32)
            .collect()
    }

    /// Output frame `m` read at input position `m · ratio` of the mono `input`
    /// (silent outside it).
    fn resample(input: &[f32], ratio: f64, frames: usize) -> Vec<f32> {
        let resampler = SincResampler::new(ratio);
        let half = resampler.reach() as i64;
        let at = |i: i64| {
            usize::try_from(i)
                .ok()
                .and_then(|i| input.get(i))
                .copied()
                .unwrap_or(0.0)
        };
        let mut window = Vec::new();
        (0..frames)
            .map(|m| {
                let x = m as f64 * ratio;
                let i = x.floor() as i64;
                window.clear();
                window.extend((i - half + 1..=i + half).flat_map(|j| [at(j), at(j)]));
                let [l, r] = resampler.interpolate(&window, x - i as f64);
                assert_eq!(l, r, "both channels alike");
                l
            })
            .collect()
    }

    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    fn db(ratio: f64) -> f64 {
        20.0 * ratio.log10()
    }

    #[test]
    fn the_reach_grows_with_the_ratio() {
        assert_eq!(SincResampler::new(0.37).reach(), 16);
        assert_eq!(SincResampler::new(1.0).reach(), 16);
        assert_eq!(SincResampler::new(2.0).reach(), 32);
        assert_eq!(SincResampler::new(10.0).reach(), 160);
    }

    #[test]
    fn kernels_are_built_once_per_ratio() {
        // A voice rebuilt for a ratio it had before (a pitch slider dragged back and
        // forth) reuses that kernel instead of computing it again.
        let a = SincResampler::new(3.7);
        assert!(a.shares_table_with(&SincResampler::new(3.7)));
        assert!(!a.shares_table_with(&SincResampler::new(3.8)));
        // Up to a ratio of one the kernel is the same for every ratio.
        assert!(SincResampler::new(0.5).shares_table_with(&SincResampler::new(0.81)));
        assert!(SincResampler::new(1.0).shares_table_with(&SincResampler::new(0.81)));
    }

    #[test]
    fn widened_kernels_are_read_off_the_prototype_exactly() {
        // The tables equal the windowed sinc computed directly for each weight (the
        // window spans 16 · stretch frames), to the precision they are stored in.
        for stretch in [1.0, 1.37, 2.0, 7.77, 20.0] {
            let half = (ZERO_CROSSINGS * stretch).ceil() as usize;
            let table = kernel_table(stretch, half);
            let cutoff = CUTOFF / stretch;
            let (taps, norm) = (2 * half, bessel_i0(KAISER_BETA));
            for (p, row) in table.chunks_exact(taps).enumerate().step_by(37) {
                let direct: Vec<f64> = (0..taps)
                    .map(|t| {
                        let d = p as f64 / PHASES as f64 + half as f64 - 1.0 - t as f64;
                        let u = d / (ZERO_CROSSINGS * stretch);
                        let window = if u.abs() >= 1.0 {
                            0.0
                        } else {
                            bessel_i0(KAISER_BETA * (1.0 - u * u).sqrt()) / norm
                        };
                        cutoff * sinc(cutoff * d) * window
                    })
                    .collect();
                let sum: f64 = direct.iter().sum();
                for (w, d) in row.iter().zip(&direct) {
                    assert!(
                        (*w as f64 - d / sum).abs() < 2e-7,
                        "{stretch}: row {p}: {w} vs {}",
                        d / sum
                    );
                }
            }
        }
    }

    #[test]
    fn ratio_one_at_whole_positions_passes_audio_unchanged() {
        // Constant levels pass exactly at every phase (each row sums to one).
        let ones = vec![0.25f32; 2_000];
        for (m, s) in resample(&ones, 1.0, 1_000).iter().enumerate().skip(40) {
            assert!((s - 0.25).abs() < 1e-6, "frame {m}: {s}");
        }
        for frac in [0.0, 0.3, 0.999] {
            let resampler = SincResampler::new(1.3);
            let window = vec![0.5f32; resampler.reach() * 4];
            let [l, _] = resampler.interpolate(&window, frac);
            assert!((l - 0.5).abs() < 1e-6, "{frac}: {l}");
        }
        // Audio well inside the pass band comes out as it went in.
        let tone = sine(1_000.0, 6_000);
        let out = resample(&tone, 1.0, 6_000);
        let error: Vec<f32> = out.iter().zip(&tone).map(|(a, b)| a - b).collect();
        let residual = db(rms(&error[100..5_900]) / rms(&tone[100..5_900]));
        assert!(residual < -70.0, "{residual} dB");
    }

    #[test]
    fn an_impulse_lands_at_its_exact_position() {
        let mut impulse = vec![0.0f32; 4_000];
        impulse[1_000] = 1.0;
        // Twice as many output frames: output 2000 reads input 1000 exactly, and the
        // response is symmetric around it.
        let out = resample(&impulse, 0.5, 4_000);
        let peak = (0..out.len())
            .max_by(|a, b| out[*a].total_cmp(&out[*b]))
            .unwrap();
        assert_eq!(peak, 2_000);
        for j in 1..40 {
            assert!(
                (out[2_000 - j] - out[2_000 + j]).abs() < 1e-4,
                "asymmetric at ±{j}"
            );
        }
        // At a ratio the impulse falls between output frames: the response's centre
        // of mass is where the impulse is.
        let ratio = 0.37;
        let out = resample(&impulse, ratio, 6_000);
        let (sum, weighted) = out.iter().enumerate().fold((0.0, 0.0), |(s, w), (m, v)| {
            (s + *v as f64, w + *v as f64 * m as f64)
        });
        let centre = weighted / sum * ratio;
        assert!((centre - 1_000.0).abs() < 0.01, "centre at {centre}");
    }

    #[test]
    fn speeding_up_removes_what_would_alias() {
        // At ten times the speed a 3 kHz tone would become 30 kHz, above the output's
        // Nyquist frequency: it is filtered out instead of folding back.
        let tone = sine(3_000.0, 60_000);
        let out = resample(&tone, 10.0, 6_000);
        let level = db(rms(&out[500..5_500]) / rms(&tone));
        assert!(level < -60.0, "3 kHz at 10×: {level} dB");
        // 1 kHz becomes 10 kHz and passes.
        let tone = sine(1_000.0, 60_000);
        let out = resample(&tone, 10.0, 6_000);
        let level = db(rms(&out[500..5_500]) / rms(&tone));
        assert!(level.abs() < 0.1, "1 kHz at 10×: {level} dB");
    }

    #[test]
    fn slowing_down_keeps_a_tone_clean() {
        // 1 kHz read at 0.37 frames per frame: a 370 Hz tone without distortion.
        let ratio = 0.37;
        let tone = sine(1_000.0, 8_000);
        let out = resample(&tone, ratio, 20_000);
        let ideal: Vec<f32> = (0..out.len())
            .map(|m| {
                let x = m as f64 * ratio;
                (0.5 * (std::f64::consts::TAU * 1_000.0 * x / RATE).sin()) as f32
            })
            .collect();
        let error: Vec<f32> = out.iter().zip(&ideal).map(|(a, b)| a - b).collect();
        let distortion = db(rms(&error[200..19_000]) / rms(&ideal[200..19_000]));
        assert!(distortion < -60.0, "{distortion} dB");
    }
}
