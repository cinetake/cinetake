use super::source::{Reader, read_complete};
use super::*;
use ct_media::{AudioChunk, AudioTimingEvidence, AudioTimingPrecision};
use std::{cell::Cell, collections::VecDeque};

fn timing(origin: i64, count: u64) -> AudioTimingEvidence {
    AudioTimingEvidence {
        origin: Time(origin),
        end: Time(origin + count as i64 * 44_100),
        output_frames: count,
        precision: AudioTimingPrecision::Exact,
        mono_stereo_only: true,
    }
}
struct Scripted {
    chunks: VecDeque<Result<Option<AudioChunk>, Error>>,
    timing: AudioTimingEvidence,
}
impl Reader for Scripted {
    fn next(&mut self, _: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, Error> {
        self.chunks.pop_front().unwrap_or(Ok(None))
    }
    fn evidence(&self) -> Option<AudioTimingEvidence> {
        Some(self.timing)
    }
}
fn chunk(pts: i64, samples: Vec<f32>) -> Result<Option<AudioChunk>, Error> {
    Ok(Some(AudioChunk {
        pts: Time(pts),
        samples,
    }))
}

#[test]
fn literal_f32_crop_keeps_sub_quantization_values_and_nonzero_origin() {
    let origin = 123_457;
    let samples: Vec<_> = (0..64_005)
        .map(|n| (n % 251) as f32 * f32::from_bits(0x3580_0000))
        .collect();
    let mut reader = Scripted {
        chunks: VecDeque::from([chunk(origin, samples.clone())]),
        timing: timing(origin, 64_005),
    };
    let audio = read_complete(
        &mut reader,
        Time(origin + 44_101)..Time(origin + 48_002 * 44_100 + 1),
        &|| false,
    )
    .unwrap();
    assert_eq!(audio.samples, samples[2..48_003]);
    assert_eq!(audio.origin, Time(origin + 88_200));
    assert_eq!(audio.source_frames, 2..48_003);
    assert_eq!(audio.source_timing.output_frames, 64_005);
    assert_eq!(audio.samples[1].to_bits(), 0x3640_0000);
    audio.validate().unwrap();
}

#[test]
fn discarded_suffix_and_unstable_eof_never_publish_prepared_audio() {
    for tail in [
        chunk(48_000 * 44_100, vec![f32::NAN]),
        chunk(48_000 * 44_100 + 1, vec![0.1]),
        Err(Error::CoverageMismatch),
    ] {
        let mut reader = Scripted {
            chunks: VecDeque::from([chunk(0, vec![0.1; 48_000]), tail]),
            timing: timing(0, 48_001),
        };
        assert!(read_complete(&mut reader, Time::ZERO..Time(48_000 * 44_100), &|| false).is_err());
    }
    let mut reader = Scripted {
        chunks: VecDeque::from([
            chunk(0, vec![0.1; 48_000]),
            Ok(None),
            chunk(48_000 * 44_100, vec![0.1]),
        ]),
        timing: timing(0, 48_000),
    };
    assert!(matches!(
        read_complete(&mut reader, Time::ZERO..Time(48_000 * 44_100), &|| false),
        Err(Error::CoverageMismatch)
    ));
}

#[test]
fn complete_frame_count_and_independent_preparation_admission() {
    let mut reader = Scripted {
        chunks: VecDeque::from([chunk(0, vec![0.1; 96_000])]),
        timing: timing(0, 96_000),
    };
    let mut audio =
        read_complete(&mut reader, Time::ZERO..Time(48_000 * 44_100), &|| false).unwrap();
    audio.samples[10] = f32::INFINITY;
    assert!(matches!(audio.validate(), Err(Error::NonfiniteSample)));
    audio.samples[10] = 0.1;
    audio.frames = 960_001;
    assert!(matches!(audio.validate(), Err(Error::RequestFrameLimit)));
    audio.frames = 47_999;
    assert!(matches!(audio.validate(), Err(Error::TooShort)));
    let mut short = Scripted {
        chunks: VecDeque::from([chunk(0, vec![0.1; 47_999])]),
        timing: timing(0, 47_999),
    };
    assert!(matches!(
        read_complete(&mut short, Time::ZERO..Time(47_999 * 44_100), &|| false),
        Err(Error::TooShort)
    ));
    let mut reader = Scripted {
        chunks: VecDeque::from([chunk(0, vec![0.1; 96_000])]),
        timing: timing(0, 96_001),
    };
    assert!(matches!(
        read_complete(&mut reader, Time::ZERO..Time(48_000 * 44_100), &|| false),
        Err(Error::CoverageMismatch)
    ));
}

#[test]
fn cancellation_inside_discarded_samples_refuses() {
    let mut reader = Scripted {
        chunks: VecDeque::from([chunk(0, vec![0.1; 160_000])]),
        timing: timing(0, 160_000),
    };
    let calls = Cell::new(0);
    let result = read_complete(
        &mut reader,
        Time(96_000 * 44_100)..Time(160_000 * 44_100),
        &|| {
            let n = calls.get() + 1;
            calls.set(n);
            n >= 8
        },
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(calls.get(), 8);
}

#[test]
fn real_float_wav_preserves_native_samples_and_rejects_wrong_global_index() {
    struct Owned(std::path::PathBuf);
    impl Drop for Owned {
        fn drop(&mut self) {
            if std::thread::panicking() {
                eprintln!("RETAINED_GENERATED_TEST_ARTIFACTS={}", self.0.display());
            } else {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        Owned(std::env::temp_dir().join(format!("ct-e20-f32-{}-{nonce}", std::process::id())));
    std::fs::create_dir(&dir.0).unwrap();
    let path = dir.0.join("literal-f32.wav");
    let values: Vec<f32> = (0..64_000)
        .map(|i| (i % 113) as f32 * 0.000001 - 0.000050)
        .collect();
    let size = (values.len() * 4) as u32;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + size).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&3_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&16_000_u32.to_le_bytes());
    bytes.extend_from_slice(&64_000_u32.to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&32_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&size.to_le_bytes());
    for sample in &values {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(&path, &bytes).unwrap();
    let audio = read_audio(&path, 0, Time(1)..Time(48_001 * 44_100 + 1), &|| false).unwrap();
    assert_eq!(audio.samples, values[1..48_002]);
    assert_eq!(audio.origin, Time(44_100));
    assert_eq!(audio.source_timing.output_frames, 64_000);
    assert!(matches!(
        read_audio(&path, 1, Time::ZERO..Time(64_000 * 44_100), &|| false),
        Err(Error::Media(ct_media::MediaError::BadStream(1)))
    ));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}
