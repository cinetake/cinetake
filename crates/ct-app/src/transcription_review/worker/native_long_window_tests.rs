//! Native recognition of an 11-minute source in windows with the real Turbo helper.
//!
//! Ignored by default. It needs the verified Turbo model and Silero VAD, two 16 kHz
//! mono 16-bit English speech WAV files (about 100 s and 75 s) and
//! `ct-speech-turbo.exe` next to the test executable:
//!
//!   CT_TURBO_MODEL, CT_TURBO_VAD, CT_TURBO_SPEECH_A, CT_TURBO_SPEECH_B
//!
//! The source puts speech A at 0 s and speech B at 560 s, between silence, so the
//! first window must end in the silence before B. Each speech is also recognized on
//! its own; the long run must place the same words at the shifted times.
use super::*;
use std::collections::BTreeMap;

const RATE: usize = 16_000;
const B_AT: usize = 560 * RATE;
const TOTAL: usize = 660 * RATE;

fn env_path(name: &str) -> PathBuf {
    let path =
        PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name} is required")));
    assert!(path.is_absolute() && path.is_file(), "{name}: {path:?}");
    path
}

/// The samples of a 16 kHz mono 16-bit PCM WAV file.
fn read_wav(path: &Path) -> Vec<i16> {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..16], b"WAVEfmt ");
    assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1, "PCM");
    assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1, "mono");
    assert_eq!(
        u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16);
    assert_eq!(&bytes[36..40], b"data");
    bytes[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect()
}

fn write_wav(path: &Path, samples: &[i16]) {
    let data = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&(RATE as u32).to_le_bytes());
    bytes.extend_from_slice(&((RATE * 2) as u32).to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

fn request(path: &Path, frames: usize, limit: RequestLimit) -> Request {
    let end = Time(frames as i64 * 44_100);
    Request {
        path: path.to_owned(),
        stream: 0,
        crop: Time::ZERO..end,
        clock: ClipClock {
            start: Time::ZERO,
            source_in: Time::ZERO,
            duration: end,
            speed_ppm: 1_000_000,
        },
        runtime: RuntimeConfig::installed_profile(
            backend::ModelProfile::LargeV3TurboQ8,
            env_path("CT_TURBO_MODEL"),
            env_path("CT_TURBO_VAD"),
        )
        .unwrap(),
        language: Language::English,
        limit,
    }
}

fn recognize(request: &Request) -> (Vec<Cue>, Vec<Status>) {
    let statuses = Mutex::new(Vec::new());
    let report = run(request, &AtomicBool::new(false), &|status| {
        statuses.lock().unwrap().push(status)
    })
    .unwrap_or_else(|error| panic!("recognition failed: {error}"));
    (report.cues, statuses.into_inner().unwrap())
}

fn words(cues: &[Cue]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for word in cues
        .iter()
        .flat_map(|cue| cue.text.split_whitespace())
        .map(|word| {
            word.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_lowercase()
        })
        .filter(|word| !word.is_empty())
    {
        *counts.entry(word).or_insert(0) += 1;
    }
    counts
}

/// Share of `expected` words (with multiplicity) also found in `actual`.
fn overlap(expected: &BTreeMap<String, usize>, actual: &BTreeMap<String, usize>) -> f64 {
    let total: usize = expected.values().sum();
    let found: usize = expected
        .iter()
        .map(|(word, count)| (*count).min(actual.get(word).copied().unwrap_or(0)))
        .sum();
    found as f64 / total.max(1) as f64
}

#[test]
#[ignore = "needs the Turbo model, Silero VAD, speech WAV files and the adjacent helper"]
fn eleven_minutes_are_recognized_in_two_windows_at_their_source_times() {
    let a = read_wav(&env_path("CT_TURBO_SPEECH_A"));
    let b = read_wav(&env_path("CT_TURBO_SPEECH_B"));
    assert!(a.len() < 120 * RATE && b.len() < 90 * RATE);
    let mut long = vec![0_i16; TOTAL];
    long[..a.len()].copy_from_slice(&a);
    long[B_AT..B_AT + b.len()].copy_from_slice(&b);

    let directory = tempfile::tempdir().unwrap();
    let paths = [
        directory.path().join("a.wav"),
        directory.path().join("b.wav"),
        directory.path().join("long.wav"),
    ];
    write_wav(&paths[0], &a);
    write_wav(&paths[1], &b);
    write_wav(&paths[2], &long);

    let (alone_a, _) = recognize(&request(&paths[0], a.len(), RequestLimit::Extended600));
    let (alone_b, _) = recognize(&request(&paths[1], b.len(), RequestLimit::Extended600));
    let (cues, statuses) = recognize(&request(&paths[2], TOTAL, RequestLimit::Long7200));
    assert!(!alone_a.is_empty() && !alone_b.is_empty());

    // Two windows, reported as parts 1 and 2 of 2.
    let parts: Vec<_> = statuses
        .iter()
        .filter_map(|status| match status {
            Status::RecognizingPart(part, total) => Some((*part, *total)),
            _ => None,
        })
        .collect();
    assert!(
        parts.contains(&(0, 2)) && parts.contains(&(1, 2)),
        "{parts:?}"
    );

    // Every cue lies on speech, never in the silence between or after.
    let seconds = |time: Time| time.ticks() as f64 / 705_600_000.0;
    let a_end = a.len() as f64 / RATE as f64;
    let b_start = B_AT as f64 / RATE as f64;
    let b_end = (B_AT + b.len()) as f64 / RATE as f64;
    let (in_a, in_b): (Vec<_>, Vec<_>) = cues
        .iter()
        .cloned()
        .partition(|cue| seconds(cue.start) < b_start - 1.0);
    for cue in &in_a {
        assert!(seconds(cue.end) <= a_end + 1.0, "{cue:?}");
    }
    for cue in &in_b {
        assert!(
            seconds(cue.start) >= b_start - 1.0 && seconds(cue.end) <= b_end + 1.0,
            "{cue:?}"
        );
    }

    // The first window holds speech A exactly as recognized alone.
    let text = |cues: &[Cue]| {
        cues.iter()
            .map(|cue| cue.text.trim())
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(text(&in_a), text(&alone_a));
    assert_eq!(
        in_a.iter()
            .map(|cue| (cue.start, cue.end))
            .collect::<Vec<_>>(),
        alone_a
            .iter()
            .map(|cue| (cue.start, cue.end))
            .collect::<Vec<_>>()
    );
    // The second window holds speech B at its shifted time.
    let share = overlap(&words(&alone_b), &words(&in_b));
    assert!(
        share >= 0.9,
        "{share}: {}\n---\n{}",
        text(&alone_b),
        text(&in_b)
    );
    let first_b = seconds(in_b.first().expect("speech B is recognized").start);
    let first_alone = seconds(alone_b[0].start) + b_start;
    assert!(
        (first_b - first_alone).abs() < 1.0,
        "{first_b} vs {first_alone}"
    );
    eprintln!(
        "long run: {} cues ({} in A, {} in B); B word overlap {share:.3}",
        cues.len(),
        in_a.len(),
        in_b.len()
    );
}
