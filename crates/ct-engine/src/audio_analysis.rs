//! Loudness of the audio clips use, for leveling and normalization.
//!
//! What is measured is what the clip's static gain receives: the source range after
//! the clip's channel mapping, noise removal and equalizer. Results are cached by
//! file, stream, source range and that processing, so moving a clip keeps its
//! measurement while trimming or splitting measures the new range. A change of speed keeps it too: the end of the range moves
//! by no more than a frame's worth of media there (the new length snaps to the frame
//! grid), and playback takes a measurement of a range ending that close as this one.
//! Playback asks in the background ([`AudioAnalysis::get_or_request`]) and meanwhile
//! plays at the gain of the measurement of the same audio that overlaps most
//! ([`AudioAnalysis::closest`]); exports measure synchronously
//! ([`AudioAnalysis::get_blocking`]) so that they always sound the same.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use ct_audio::dsp::{self, DENOISE_RATE, Denoiser, Loudness, LoudnessMeter};
use ct_media::{AudioDecoder, MediaError};
use ct_model::audio::{ChannelMode, Equalizer};
use ct_model::{AudioProps, Clip, ClipSource, Project, Time};

/// Measurements decode at this rate and channel count, whatever the output device
/// uses, so that playback and every export get the same gain. It is also the rate
/// the noise removal works at.
const ANALYSIS_RATE: u32 = DENOISE_RATE;
const ANALYSIS_CHANNELS: u16 = 2;
/// Background requests beyond this many are dropped, oldest first: while a clip is
/// being trimmed only its latest range matters.
const MAX_QUEUED: usize = 8;

mod checked_measurement;

/// What a clip's audio passes through before its static gain besides the noise
/// removal: its channel mapping and its equalizer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Shaping {
    pub channels: ChannelMode,
    /// The equalizer's settings within their ranges as `f32` bits (the high-pass
    /// switch first), in a canonical form: settings that make no difference are left
    /// at their defaults, and a flat equalizer counts as none (it passes the sound
    /// bit-exact).
    equalizer: Option<[u32; 6]>,
}

impl Shaping {
    /// The shaping of a clip's `audio`.
    pub fn of(audio: &AudioProps) -> Self {
        let equalizer = audio
            .effects
            .equalizer
            .map(|eq| eq.sanitized())
            .filter(|eq| !eq.is_flat())
            .map(|eq| {
                let default = Equalizer::default();
                // -0 dB and 0 dB sound alike.
                let gain = |db: f32| if db == 0.0 { 0.0f32 } else { db };
                [
                    u32::from(eq.high_pass),
                    if eq.high_pass {
                        eq.high_pass_hz
                    } else {
                        default.high_pass_hz
                    }
                    .to_bits(),
                    gain(eq.low_db).to_bits(),
                    gain(eq.mid_db).to_bits(),
                    if eq.mid_db == 0.0 {
                        default.mid_hz
                    } else {
                        eq.mid_hz
                    }
                    .to_bits(),
                    gain(eq.high_db).to_bits(),
                ]
            });
        Self {
            channels: audio.channels,
            equalizer,
        }
    }

    /// The equalizer settings it measures with.
    pub fn equalizer(&self) -> Option<Equalizer> {
        self.equalizer.map(|bits| Equalizer {
            high_pass: bits[0] != 0,
            high_pass_hz: f32::from_bits(bits[1]),
            low_db: f32::from_bits(bits[2]),
            mid_db: f32::from_bits(bits[3]),
            mid_hz: f32::from_bits(bits[4]),
            high_db: f32::from_bits(bits[5]),
        })
    }
}

/// What is measured: a source range of one audio stream of a file, after channel
/// mapping, noise removal and equalizer. (Keys are equal when they measure the same:
/// `snap` is how they are looked up.)
#[derive(Debug, Clone)]
pub struct AnalysisKey {
    /// A group's mixed source; file-backed keys leave this empty. Equality includes
    /// child edits and the resolved media table, so relinking invalidates analysis.
    pub group: Option<Arc<Project>>,
    pub path: PathBuf,
    pub stream: usize,
    /// Source range `[start, end)`.
    pub range: (Time, Time),
    /// Amount of the clip's noise removal (`f32` bits), which runs before the static
    /// gain; `None` without noise removal.
    pub noise_removal: Option<u32>,
    /// The channel mapping and equalizer, which run before the static gain too.
    pub shaping: Shaping,
    /// How far the end of the range moves when the clip's speed changes (the new
    /// length snaps to the frame grid, or the speed is rounded down to fit a length):
    /// playback takes a measurement of a range ending that close for this one.
    pub snap: Time,
}

impl PartialEq for AnalysisKey {
    fn eq(&self, other: &Self) -> bool {
        self.same_audio(other) && self.range == other.range
    }
}

impl Eq for AnalysisKey {}

impl Hash for AnalysisKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Group snapshots contain floating-point curves. Equality compares them;
        // hashing just their kind permits collisions without losing correctness.
        self.group.is_some().hash(state);
        self.path.hash(state);
        self.stream.hash(state);
        self.range.hash(state);
        self.noise_removal.hash(state);
        self.shaping.hash(state);
    }
}

impl AnalysisKey {
    /// The audio a clip plays (`None` for clips without audio or missing media).
    pub fn of(project: &Project, clip: &Clip) -> Option<Self> {
        let (group, path, stream) = match &clip.source {
            ClipSource::Group(group) => (
                Some(Arc::new(crate::nested::child_project(project, group))),
                PathBuf::new(),
                0,
            ),
            ClipSource::Media {
                media,
                audio_stream: Some(stream),
                ..
            } => (None, project.media(*media)?.path.clone(), *stream),
            _ => return None,
        };
        // A frame of the timeline grid at the clip's speed, the rounding of a fitted
        // speed (1 ppm of the length) and of the mapping.
        let frame = clip
            .speed
            .source_len(project.settings.frame_rate.frame_duration());
        let snap = frame + Time(clip.duration.ticks() / 1_000_000 + 2);
        Some(Self {
            group,
            path,
            stream,
            // The media the clip plays, whatever its speed.
            range: (clip.source_in, clip.source_out()),
            noise_removal: clip
                .audio
                .effects
                .noise_removal
                .filter(|n| n.amount > 0.0)
                .map(|n| n.amount.to_bits()),
            shaping: Shaping::of(&clip.audio),
            snap,
        })
    }

    /// Whether `other` measures the same audio (perhaps of another range).
    fn same_source(&self, other: &Self) -> bool {
        self.path == other.path && self.stream == other.stream && self.group == other.group
    }

    /// Whether `other` measures the same audio (perhaps of another range) after the
    /// same channel mapping, noise removal and equalizer.
    fn same_audio(&self, other: &Self) -> bool {
        self.same_source(other)
            && self.noise_removal == other.noise_removal
            && self.shaping == other.shaping
    }

    /// Whether `other` measures the same range with another noise removal amount,
    /// channel mapping or equalizer (a slider being dragged).
    fn same_range(&self, other: &Self) -> bool {
        self.same_source(other) && self.range == other.range
    }

    /// Whether a measurement of `other` counts as one of this key: the same audio from
    /// the same start, ending within [`Self::snap`].
    fn snapped(&self, other: &Self) -> bool {
        self.same_audio(other)
            && self.range.0 == other.range.0
            && (self.range.1 - other.range.1).abs() <= self.snap
    }
}

enum Entry {
    Pending,
    Done(Loudness),
}

/// Unreadable audio is treated as unmeasurable: leveling then leaves it unchanged.
const UNMEASURABLE: Loudness = Loudness {
    integrated_lufs: None,
    peak: 0.0,
};

#[derive(Default)]
struct Queue {
    keys: Vec<AnalysisKey>,
    worker_running: bool,
}

#[derive(Default)]
struct Shared {
    entries: Mutex<HashMap<AnalysisKey, Entry>>,
    queue: Mutex<Queue>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere cannot leave the maps inconsistent: keep using them.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Cache of loudness measurements (cheap to clone; clones share the cache).
#[derive(Clone, Default)]
pub struct AudioAnalysis {
    shared: Arc<Shared>,
}

impl AudioAnalysis {
    pub fn new() -> Self {
        Self::default()
    }

    /// Compatibility default for callers without an explicit source owner.
    /// Timeline players and export jobs use private contexts so accepted source
    /// replacement cannot inherit measurements from a previous snapshot.
    pub fn shared() -> &'static AudioAnalysis {
        static SHARED: OnceLock<AudioAnalysis> = OnceLock::new();
        SHARED.get_or_init(AudioAnalysis::new)
    }

    /// The measurement if it is done (nothing is requested), or that of a range ending
    /// within the key's `snap` (a change of speed).
    pub fn get(&self, key: &AnalysisKey) -> Option<Loudness> {
        let entries = lock(&self.shared.entries);
        match entries.get(key) {
            Some(Entry::Done(loudness)) => Some(*loudness),
            _ => snapped(&entries, key),
        }
    }

    /// The measurement if it is done (or that of a range ending within the key's
    /// `snap`); otherwise measures it on a background thread and returns `None` until
    /// then.
    pub fn get_or_request(&self, key: &AnalysisKey) -> Option<Loudness> {
        {
            let mut entries = lock(&self.shared.entries);
            match entries.get(key) {
                Some(Entry::Done(loudness)) => return Some(*loudness),
                Some(Entry::Pending) => return snapped(&entries, key),
                None => {
                    if let Some(loudness) = snapped(&entries, key) {
                        return Some(loudness);
                    }
                    entries.insert(key.clone(), Entry::Pending);
                }
            }
        }
        let mut queue = lock(&self.shared.queue);
        // While the noise removal amount is being dragged only its latest value
        // matters: earlier ones still waiting are dropped.
        let superseded: Vec<AnalysisKey> = queue
            .keys
            .extract_if(.., |queued| queued.same_range(key))
            .collect();
        queue.keys.push(key.clone());
        let overflow = queue.keys.len().saturating_sub(MAX_QUEUED);
        let dropped = superseded.into_iter().chain(queue.keys.drain(..overflow));
        let mut entries = lock(&self.shared.entries);
        for key in dropped {
            // Forgotten, so that it is requested again when needed.
            entries.remove(&key);
        }
        drop(entries);
        if !queue.worker_running {
            queue.worker_running = true;
            let shared = self.shared.clone();
            let spawned = std::thread::Builder::new()
                .name("audio-analysis".into())
                .spawn(move || work(&shared));
            if let Err(err) = spawned {
                log::warn!("audio analysis thread: {err}");
                queue.worker_running = false;
            }
        }
        None
    }

    /// The measurement of exactly the key's range, measured now if needed (exports
    /// sound the same whatever was measured before).
    pub fn get_blocking(&self, key: &AnalysisKey) -> Loudness {
        if let Some(Entry::Done(loudness)) = lock(&self.shared.entries).get(key) {
            return *loudness;
        }
        let loudness = measure(key, self);
        store_measurement(&self.shared, key.clone(), loudness);
        loudness
    }

    /// The measurement of the same audio whose range overlaps the key's most (the
    /// clip before it was trimmed or split, say): the gain to play with while the
    /// key's own range is measured.
    pub fn closest(&self, key: &AnalysisKey) -> Option<Loudness> {
        let overlap = |other: &AnalysisKey| {
            let (start, end) = (
                key.range.0.max(other.range.0),
                key.range.1.min(other.range.1),
            );
            end - start
        };
        lock(&self.shared.entries)
            .iter()
            .filter_map(|(other, entry)| match entry {
                Entry::Done(loudness) if other.same_audio(key) && overlap(other) > Time::ZERO => {
                    Some((
                        overlap(other),
                        (other.range.0 - key.range.0).abs(),
                        *loudness,
                    ))
                }
                _ => None,
            })
            .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, _, loudness)| loudness)
    }

    /// Marks `key` as being measured without measuring it: the test decides when the
    /// measurement arrives ([`Self::finish`]).
    #[cfg(test)]
    pub(crate) fn hold(&self, key: &AnalysisKey) {
        lock(&self.shared.entries).insert(key.clone(), Entry::Pending);
    }

    /// Lets the measurement of `key` arrive with `loudness`.
    #[cfg(test)]
    pub(crate) fn finish(&self, key: &AnalysisKey, loudness: Loudness) {
        lock(&self.shared.entries).insert(key.clone(), Entry::Done(loudness));
    }
}

/// A measurement done of a range ending within the key's `snap` (the nearest).
fn snapped(entries: &HashMap<AnalysisKey, Entry>, key: &AnalysisKey) -> Option<Loudness> {
    entries
        .iter()
        .filter_map(|(other, entry)| match entry {
            Entry::Done(loudness) if key.snapped(other) => {
                Some(((other.range.1 - key.range.1).abs(), *loudness))
            }
            _ => None,
        })
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, loudness)| loudness)
}

/// Background worker: measures queued keys, newest first, then exits.
fn work(shared: &Arc<Shared>) {
    let analysis = AudioAnalysis {
        shared: shared.clone(),
    };
    loop {
        let key = {
            let mut queue = lock(&shared.queue);
            match queue.keys.pop() {
                Some(key) => key,
                None => {
                    queue.worker_running = false;
                    return;
                }
            }
        };
        let loudness = measure(&key, &analysis);
        store_measurement(shared, key, loudness);
    }
}

fn store_measurement(shared: &Shared, key: AnalysisKey, loudness: Loudness) {
    let mut entries = lock(&shared.entries);
    if key.group.is_some() {
        // Keep only a small set of complete group snapshots after repeated edits.
        let old: Vec<_> = entries
            .iter()
            .filter(|(candidate, value)| {
                candidate.group.is_some() && **candidate != key && matches!(value, Entry::Done(_))
            })
            .map(|(key, _)| key.clone())
            .collect();
        for stale in old.iter().take(old.len().saturating_sub(7)) {
            entries.remove(stale);
        }
    }
    entries.insert(key, Entry::Done(loudness));
}

fn measure(key: &AnalysisKey, analysis: &AudioAnalysis) -> Loudness {
    analyze_with_analysis(key, analysis).unwrap_or_else(|err| {
        log::warn!(
            "loudness of {} (stream {}): {err}",
            key.path.display(),
            key.stream
        );
        UNMEASURABLE
    })
}

/// Decodes the key's range, runs its noise removal and measures the result.
pub fn analyze(key: &AnalysisKey) -> Result<Loudness, MediaError> {
    analyze_with_analysis(key, AudioAnalysis::shared())
}

/// Shortest stretch whose integrated loudness leveling uses: EBU R128 integrates whole
/// 400 ms blocks, and a shorter range (a word kept between two cuts) has none.
pub(crate) const MIN_LEVELED: Time = Time::from_millis(500);

// Recursive group measurements inherit the caller's selected cache. A fresh
// private owner must not reuse child gains from the process-wide cache.
fn analyze_with_analysis(
    key: &AnalysisKey,
    analysis: &AudioAnalysis,
) -> Result<Loudness, MediaError> {
    let own = analyze_range(key, key.range, analysis)?;
    let media_end = key.group.as_ref().map(|group| group.timeline.end());
    // Unreadable surroundings leave the range as measured.
    let Ok(loudness) = with_surroundings(own, key.range, media_end, |range| {
        Ok::<_, std::convert::Infallible>(analyze_range(key, range, analysis).ok())
    });
    Ok(loudness)
}

/// The loudness leveling uses for a range measured as `own`. Without one of its own
/// (shorter than [`MIN_LEVELED`], not silent), leveling would leave the range at 0 dB,
/// far off the leveled parts around it: it takes that of the first of its
/// [`surroundings`] that has one, which `measure` measures (`None`: unreadable). Its
/// peak, which normalization uses, stays its own. The key stays the range's, so
/// playback and export measure it alike; the checked mixer applies the same rule.
pub(crate) fn with_surroundings<E>(
    own: Loudness,
    range: (Time, Time),
    media_end: Option<Time>,
    mut measure: impl FnMut((Time, Time)) -> Result<Option<Loudness>, E>,
) -> Result<Loudness, E> {
    let (start, end) = range;
    if own.integrated_lufs.is_some() || own.peak <= 0.0 || end - start >= MIN_LEVELED {
        return Ok(own);
    }
    for around in surroundings(range, media_end) {
        if let Some(around) = measure(around)?
            && around.integrated_lufs.is_some()
        {
            return Ok(Loudness {
                integrated_lufs: around.integrated_lufs,
                peak: own.peak,
            });
        }
    }
    Ok(own)
}

/// Stretches of [`MIN_LEVELED`] around a shorter `range`, nearest first: centered on
/// it (from zero for a range near the start, and ending at `media_end` when that is
/// known), then, as the length of a file is not known here, the one ending where the
/// range ends, for a file that ends before the centered stretch does.
pub(crate) fn surroundings(
    (start, end): (Time, Time),
    media_end: Option<Time>,
) -> Vec<(Time, Time)> {
    let pad = (MIN_LEVELED - (end - start)) / 2;
    let mut from = (start - pad).max(Time::ZERO);
    if let Some(media_end) = media_end {
        from = from.min((media_end - MIN_LEVELED).max(Time::ZERO));
    }
    let mut ranges = vec![(from, from + MIN_LEVELED)];
    let before = end - MIN_LEVELED;
    if media_end.is_none() && before >= Time::ZERO && before != from {
        ranges.push((before, end));
    }
    ranges
}

/// Decodes `range` of the key's audio, runs its noise removal and measures the result.
fn analyze_range(
    key: &AnalysisKey,
    range: (Time, Time),
    analysis: &AudioAnalysis,
) -> Result<Loudness, MediaError> {
    if let Some(group) = &key.group {
        return Ok(crate::group_audio::measure(
            group.clone(),
            range,
            key.noise_removal,
            key.shaping,
            analysis.clone(),
        ));
    }
    let (start, end) = range;
    let mut decoder = AudioDecoder::open(
        &key.path,
        Some(key.stream),
        ANALYSIS_RATE,
        ANALYSIS_CHANNELS,
    )?;
    if start > Time::ZERO {
        decoder.seek(start)?;
    }
    let mut meter = Measurement::new(key.noise_removal.map(f32::from_bits), key.shaping);
    while let Some(mut chunk) = decoder.next_chunk()? {
        if !chunk.trim_before(start, ANALYSIS_RATE, ANALYSIS_CHANNELS) {
            continue;
        }
        if chunk.pts >= end {
            break;
        }
        let frames = (end - chunk.pts).to_samples(ANALYSIS_RATE).max(0) as usize;
        let count = chunk.samples.len().min(frames * ANALYSIS_CHANNELS as usize);
        // Measured as the mixer plays them (see `SourceBuffer::read_from`): a corrupt
        // float source's infinities and NaN are silence, not a peak that would turn a
        // normalized clip down as far as it goes.
        for sample in &mut chunk.samples[..count] {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        meter.add(&chunk.samples[..count]);
        if count < chunk.samples.len() {
            break;
        }
    }
    Ok(meter.finish())
}

/// Measures audio as the clip's static gain receives it: after its channel mapping,
/// its noise removal, which works on whole blocks counted from the start of the
/// range, and its equalizer, like the clip's effects chain when the clip plays from
/// its start.
pub(crate) struct Measurement {
    meter: LoudnessMeter,
    channels: ChannelMode,
    denoiser: Option<Denoiser>,
    equalizer: Option<dsp::Equalizer>,
    /// Interleaved input waiting for a whole block.
    block: Vec<f32>,
    /// Mapped and equalized input (without noise removal).
    shaped: Vec<f32>,
    /// Frames fed in and frames measured: the denoised output lags by one block.
    input: usize,
    measured: usize,
    /// Leading output frames that precede the input (the latency).
    skip: usize,
}

impl Measurement {
    pub(crate) fn new(noise_removal: Option<f32>, shaping: Shaping) -> Self {
        Self {
            meter: LoudnessMeter::new(ANALYSIS_CHANNELS as u32, ANALYSIS_RATE),
            channels: shaping.channels,
            denoiser: noise_removal
                .filter(|amount| *amount > 0.0)
                .map(Denoiser::new),
            equalizer: Self::equalizer(shaping),
            block: Vec::with_capacity(Denoiser::FRAME * 2),
            shaped: Vec::new(),
            input: 0,
            measured: 0,
            skip: Denoiser::LATENCY,
        }
    }

    fn equalizer(shaping: Shaping) -> Option<dsp::Equalizer> {
        shaping
            .equalizer()
            .map(|eq| dsp::Equalizer::new(&eq, ANALYSIS_RATE))
    }

    /// Whether the input is measured as it comes.
    fn passes_through(&self) -> bool {
        self.channels.is_stereo() && self.denoiser.is_none() && self.equalizer.is_none()
    }

    /// Puts the input mapped and equalized into `shaped` (without noise removal; with
    /// it, see `add_block_input`).
    fn shape(&mut self, samples: &[f32]) {
        self.shaped.clear();
        self.shaped.extend_from_slice(samples);
        dsp::map_channels(self.channels, &mut self.shaped);
        if let Some(equalizer) = &mut self.equalizer {
            equalizer.process(&mut self.shaped);
        }
    }

    /// Adds a mapped input frame to the noise removal's block; `true` when the block
    /// is full.
    fn add_block_input(&mut self, frame: &[f32; 2]) -> bool {
        let mut frame = *frame;
        dsp::map_channels(self.channels, &mut frame);
        self.block.extend_from_slice(&frame);
        self.input += 1;
        self.block.len() == Denoiser::FRAME * 2
    }

    /// Adds interleaved stereo samples.
    pub(crate) fn add(&mut self, samples: &[f32]) {
        if self.passes_through() {
            self.meter.add(samples);
            return;
        }
        if self.denoiser.is_none() {
            self.shape(samples);
            self.meter.add(&self.shaped);
            return;
        }
        for frame in samples.as_chunks::<2>().0 {
            if self.add_block_input(frame) {
                self.process_block();
            }
        }
    }

    fn process_block(&mut self) {
        let Some(denoiser) = &mut self.denoiser else {
            return;
        };
        self.block.resize(Denoiser::FRAME * 2, 0.0);
        denoiser.process_block(&mut self.block);
        // Like the effects chain, the equalizer runs on the whole denoised block.
        if let Some(equalizer) = &mut self.equalizer {
            equalizer.process(&mut self.block);
        }
        let skip = self.skip.min(Denoiser::FRAME);
        self.skip -= skip;
        let count = (Denoiser::FRAME - skip).min(self.input - self.measured);
        self.meter.add(&self.block[skip * 2..(skip + count) * 2]);
        self.measured += count;
        self.block.clear();
    }

    pub(crate) fn finish(mut self) -> Loudness {
        // Silence after the end pushes the last input out of the noise removal.
        while self.denoiser.is_some() && self.measured < self.input {
            self.process_block();
        }
        self.meter.loudness()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_measure_the_media_range_whatever_the_speed() {
        use ct_model::{MediaId, MediaInfo, MediaItem, Speed};
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(1),
            path: "voice.wav".into(),
            name: "voice.wav".into(),
            info: MediaInfo {
                duration: Time::from_seconds(20.0),
                container: "wav".into(),
                video: vec![],
                audio: vec![],
                file_size: 0,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        let normal = Clip::new(
            Time::from_seconds(1.0),
            Time::from_seconds(4.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            },
            Time::from_seconds(3.0),
            Some(Time::from_seconds(20.0)),
        );
        // The same 4 s of the file, played twice as fast.
        let mut fast = normal.clone();
        fast.speed = Speed::from_factor(2.0);
        fast.duration = Time::from_seconds(2.0);
        let key = AnalysisKey::of(&project, &normal).unwrap();
        assert_eq!(
            key.range,
            (Time::from_seconds(3.0), Time::from_seconds(7.0))
        );
        let fast_key = AnalysisKey::of(&project, &fast).unwrap();
        assert_eq!(fast_key, key);
        // Snapped to 30 fps, the end moves by up to a frame of media at its speed.
        let ms = |t: Time| t.as_seconds() * 1000.0;
        assert!((ms(key.snap) - 33.34).abs() < 0.01, "{:?}", key.snap);
        assert!(
            (ms(fast_key.snap) - 66.67).abs() < 0.01,
            "{:?}",
            fast_key.snap
        );
    }

    /// A key of `voice.wav` for the range `from..to` (seconds), with a snap of 20 ms.
    fn range_key(from: f64, to: f64, noise_removal: Option<f32>) -> AnalysisKey {
        AnalysisKey {
            group: None,
            path: "voice.wav".into(),
            stream: 0,
            range: (Time::from_seconds(from), Time::from_seconds(to)),
            noise_removal: noise_removal.map(f32::to_bits),
            shaping: Shaping::default(),
            snap: Time::from_millis(20),
        }
    }

    fn loudness(lufs: f64) -> Loudness {
        Loudness {
            integrated_lufs: Some(lufs),
            peak: 0.5,
        }
    }

    #[test]
    fn ranges_ending_within_the_snap_share_the_measurement() {
        let analysis = AudioAnalysis::new();
        analysis.finish(&range_key(3.0, 7.0, None), loudness(-20.0));
        analysis.finish(&range_key(3.0, 7.03, None), loudness(-21.0));
        // A speed change moved the end a little: the nearest measurement counts.
        assert_eq!(
            analysis.get(&range_key(3.0, 7.01, None)),
            Some(loudness(-20.0))
        );
        assert_eq!(
            analysis.get(&range_key(3.0, 7.02, None)),
            Some(loudness(-21.0))
        );
        assert_eq!(
            analysis.get_or_request(&range_key(3.0, 6.99, None)),
            Some(loudness(-20.0))
        );
        // Another start, a longer way off, or another noise removal: another range.
        let queue = || lock(&analysis.shared.queue).keys.len();
        lock(&analysis.shared.queue).worker_running = true;
        for other in [
            range_key(3.01, 7.0, None),
            range_key(3.0, 6.97, None),
            range_key(3.0, 7.0, Some(0.5)),
        ] {
            assert_eq!(analysis.get(&other), None, "{other:?}");
            let queued = queue();
            assert_eq!(analysis.get_or_request(&other), None, "{other:?}");
            assert_eq!(queue(), queued + 1, "{other:?} is measured");
        }
        // Being measured, a snapped measurement serves meanwhile.
        let pending = range_key(3.0, 7.005, None);
        analysis.hold(&pending);
        assert_eq!(analysis.get_or_request(&pending), Some(loudness(-20.0)));
    }

    #[test]
    fn the_closest_measurement_overlaps_most() {
        let analysis = AudioAnalysis::new();
        assert_eq!(analysis.closest(&range_key(0.0, 10.0, None)), None);
        analysis.finish(&range_key(0.0, 10.0, None), loudness(-20.0));
        analysis.finish(&range_key(8.0, 30.0, None), loudness(-30.0));
        analysis.finish(&range_key(0.0, 10.0, Some(0.5)), loudness(-40.0));
        // Trimmed, or the first part of a split: within the first measurement.
        assert_eq!(
            analysis.closest(&range_key(0.0, 6.0, None)),
            Some(loudness(-20.0))
        );
        assert_eq!(
            analysis.closest(&range_key(4.0, 10.0, None)),
            Some(loudness(-20.0))
        );
        // Mostly in the second one.
        assert_eq!(
            analysis.closest(&range_key(9.0, 20.0, None)),
            Some(loudness(-30.0))
        );
        // Only the same audio after the same noise removal counts.
        assert_eq!(
            analysis.closest(&range_key(1.0, 5.0, Some(0.5))),
            Some(loudness(-40.0))
        );
        assert_eq!(analysis.closest(&range_key(40.0, 50.0, None)), None);
    }

    #[test]
    fn noise_removal_measurement_keeps_every_frame() {
        // Almost no noise removal passes the input through, one block late: the
        // measurement sees exactly the input frames, the first and the last included.
        for frames in [1, 479, 480, 1000] {
            for (at, chunk) in [(0, 7), (frames - 1, 333)] {
                let mut samples = vec![0.0f32; frames * 2];
                samples[at * 2] = 0.5;
                let mut measurement = Measurement::new(Some(1e-6), Shaping::default());
                for part in samples.chunks(chunk * 2) {
                    measurement.add(part);
                }
                assert!(measurement.denoiser.is_some());
                let peak = measurement.finish().peak;
                assert!(
                    (peak - 0.5).abs() < 1e-3,
                    "{frames} frames, click at {at}: {peak}"
                );
            }
        }
    }

    /// Writes 5 s of a quiet 440 Hz stereo tone (amplitude 0.02, about -35 LUFS) as a
    /// 16-bit WAV at the analysis rate, with a short louder click 2.35 s in.
    fn write_quiet_voice(path: &std::path::Path) {
        let rate = ANALYSIS_RATE;
        let frames = 5 * rate;
        let data = frames * 4;
        let mut bytes = Vec::with_capacity(44 + data as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 4).to_le_bytes());
        bytes.extend_from_slice(&4_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        let click = (2.35 * rate as f64) as u32;
        for i in 0..frames {
            let phase = 2.0 * std::f64::consts::PI * 440.0 * i as f64 / rate as f64;
            let amplitude = if (click..click + 2).contains(&i) {
                0.2
            } else {
                0.02 * phase.sin()
            };
            let sample = (amplitude * i16::MAX as f64) as i16;
            bytes.extend_from_slice(&sample.to_le_bytes());
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn parts_shorter_than_a_loudness_block_are_leveled_like_their_surroundings() {
        use ct_model::audio::{AudioEffects, Leveling};
        let dir = std::env::temp_dir().join(format!(
            "ct-analysis-short-parts-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("voice.wav");
        write_quiet_voice(&path);
        let key = |from: f64, to: f64| AnalysisKey {
            group: None,
            path: path.clone(),
            stream: 0,
            range: (Time::from_seconds(from), Time::from_seconds(to)),
            noise_removal: None,
            shaping: Shaping::default(),
            snap: Time::ZERO,
        };
        let leveling = AudioEffects {
            leveling: Some(Leveling { target_lufs: -16.0 }),
            ..Default::default()
        };
        // A private cache: playback and export both measure through `measure`.
        let analysis = AudioAnalysis::new();
        let neighbour = analysis.get_blocking(&key(0.5, 2.0)).gain_db(&leveling);
        assert!(neighbour > 15.0, "{neighbour}");
        // A 300 ms word between two cuts, at the start and at the end of the file.
        for (from, to) in [(2.0, 2.3), (0.0, 0.3), (4.7, 5.0)] {
            let part = analysis.get_blocking(&key(from, to));
            assert!(part.integrated_lufs.is_some(), "{from}..{to}");
            let gain = part.gain_db(&leveling);
            assert!(
                (gain - neighbour).abs() < 1.0,
                "{from}..{to}: {gain} vs {neighbour}"
            );
            // Its peak stays its own: the click after it is not in the part.
            assert!(
                (part.peak - 0.02).abs() < 0.001,
                "{from}..{to}: {}",
                part.peak
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes `frames` of 32-bit float stereo at the analysis rate as a WAV.
    fn write_float_wav(path: &std::path::Path, frames: u32, sample: impl Fn(u32) -> [f32; 2]) {
        let rate = ANALYSIS_RATE;
        let data = frames * 8;
        let mut bytes = Vec::with_capacity(44 + data as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&3_u16.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 8).to_le_bytes());
        bytes.extend_from_slice(&8_u16.to_le_bytes());
        bytes.extend_from_slice(&32_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for i in 0..frames {
            for value in sample(i) {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn non_finite_samples_of_a_corrupt_float_file_measure_as_silence() {
        use ct_model::audio::{AudioEffects, Leveling, Normalize};
        let dir = std::env::temp_dir().join(format!(
            "ct-analysis-non-finite-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let tone = |i: u32| {
            let phase = 2.0 * std::f64::consts::PI * 440.0 * i as f64 / ANALYSIS_RATE as f64;
            (0.25 * phase.sin()) as f32
        };
        let clean = dir.join("clean.wav");
        write_float_wav(&clean, ANALYSIS_RATE, |i| [tone(i), -tone(i)]);
        // One infinite sample and one NaN, where the tone is near zero anyway.
        let corrupt = dir.join("corrupt.wav");
        write_float_wav(&corrupt, ANALYSIS_RATE, |i| match i {
            12_000 => [f32::INFINITY, -tone(i)],
            24_000 => [tone(i), f32::NAN],
            _ => [tone(i), -tone(i)],
        });
        let key = |path: &std::path::Path| AnalysisKey {
            group: None,
            path: path.to_path_buf(),
            stream: 0,
            range: (Time::ZERO, Time::from_seconds(1.0)),
            noise_removal: None,
            shaping: Shaping::default(),
            snap: Time::ZERO,
        };
        let analysis = AudioAnalysis::new();
        let (clean, corrupt) = (
            analysis.get_blocking(&key(&clean)),
            analysis.get_blocking(&key(&corrupt)),
        );
        assert!(clean.peak > 0.2, "{clean:?}");
        assert!(
            (corrupt.peak - clean.peak).abs() < 1e-4,
            "{corrupt:?} vs {clean:?}"
        );
        let normalize = AudioEffects {
            normalize: Some(Normalize { peak_db: -1.0 }),
            ..Default::default()
        };
        let gain = clean.gain_db(&normalize);
        assert!(gain > 10.0, "{gain}");
        assert!(
            (corrupt.gain_db(&normalize) - gain).abs() < 0.01,
            "{corrupt:?}"
        );
        let leveling = AudioEffects {
            leveling: Some(Leveling { target_lufs: -16.0 }),
            ..Default::default()
        };
        let gain = clean.gain_db(&leveling);
        assert!(
            (corrupt.gain_db(&leveling) - gain).abs() < 0.1,
            "{corrupt:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_newer_noise_removal_amount_replaces_the_queued_request() {
        let analysis = AudioAnalysis::new();
        // No worker: the requests stay queued.
        lock(&analysis.shared.queue).worker_running = true;
        let key = |amount: Option<f32>, end: i64| AnalysisKey {
            group: None,
            path: "voice.wav".into(),
            stream: 0,
            range: (Time::ZERO, Time::from_millis(end)),
            noise_removal: amount.map(f32::to_bits),
            shaping: Shaping::default(),
            snap: Time::ZERO,
        };
        for k in [
            key(Some(0.2), 1000),
            key(Some(0.3), 1000),
            key(None, 2000),
            key(Some(0.4), 1000),
        ] {
            assert_eq!(analysis.get_or_request(&k), None);
        }
        assert_eq!(
            lock(&analysis.shared.queue).keys,
            [key(None, 2000), key(Some(0.4), 1000)]
        );
        let entries = lock(&analysis.shared.entries);
        assert_eq!(entries.len(), 2, "the replaced requests are forgotten");
    }
}
