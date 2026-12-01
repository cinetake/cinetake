use super::*;
use crate::session::SessionMux;
use ct_media::{AudioDecoder, AudioSettings, AudioStream, MediaWriter};
use ct_model::Time;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const CALLBACK_NS: u64 = 1_000_000_000;
const AHEAD_NS: u64 = 3_600_000_000_000;
const LATENCY_US: [u64; 8] = [600, 1500, 2700, 1100, 2300, 1600, 2800, 2000];

struct Owned {
    directory: PathBuf,
    path: PathBuf,
}

impl Owned {
    fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let directory = target.join(format!(
            "mic-independent-{}-{stamp}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("generated.mka");
        Self { directory, path }
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // Only the file and directory exclusively created by this fixture.
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}

fn duration(frames: usize, rate: u32) -> Duration {
    Duration::from_nanos((frames as u128 * 1_000_000_000 / u128::from(rate)) as u64)
}

fn latency(index: usize, rate: u32) -> Duration {
    // Keep short high-rate packet receipts chronological. This is a generated
    // delivery pattern, not a measurement of any real capture device.
    Duration::from_nanos(
        LATENCY_US[index % LATENCY_US.len()] * 1_000 * 48_000 / u64::from(rate.max(48_000)),
    )
}

fn pair(frame: usize) -> [f32; 2] {
    let value = (frame + 1) as f32 / 65_536.0;
    [value, -value]
}

fn record(rate: u32, sizes: &[usize], lost: &[usize], ahead: bool) -> (Vec<f32>, Vec<f32>) {
    let owned = Owned::new();
    let stream = AudioStream {
        settings: AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: rate,
            channels: 2,
            bitrate: None,
        },
        title: Some("generated independent microphone".into()),
    };
    let writer = MediaWriter::create_recording(&owned.path, &[], &[stream]).unwrap();
    let mut mux = SessionMux::new(writer, vec![], vec![rate]);
    let clock = RecordingClock::start();
    let rough = Instant::now() + Duration::from_millis(40);
    let rough_time = clock.at(rough).unwrap();
    // Place the first source sample safely inside a recording sample cell. This
    // avoids making the independent integer reference depend on nanosecond ties.
    let desired = Time::from_samples(rough_time.to_samples(rate) + 1, rate)
        + Time::from_rational(1, 1, 4 * i64::from(rate));
    let start = rough + Duration::from_secs_f64((desired - rough_time).as_seconds());
    let mapped_start = start
        + if ahead {
            latency(0, rate)
        } else {
            Duration::ZERO
        };
    let prefix = clock.at(mapped_start).unwrap().to_samples(rate) as usize;
    let total = sizes.iter().sum::<usize>();
    let finish = clock
        .at(mapped_start + duration(total, rate) + Duration::from_millis(20))
        .unwrap();
    let mut expected = vec![0.0; finish.to_samples(rate) as usize * 2];
    let mut timestamps = AudioTimestamps::default();
    let mut source_at = 0;
    let mut last_receipt = None;
    for (index, &frames) in sizes.iter().enumerate() {
        let source_end = source_at + frames;
        if !lost.contains(&index) {
            let capture = duration(source_at, rate);
            let end = duration(source_end, rate);
            let arrival = end + latency(index, rate);
            let receipt = start + arrival;
            assert!(
                last_receipt.is_none_or(|previous| receipt > previous),
                "fixture receipts must be chronological"
            );
            last_receipt = Some(receipt);
            let received = timestamps.end(
                receipt,
                cpal::InputStreamTimestamp {
                    callback: cpal::StreamInstant::from_nanos(
                        CALLBACK_NS + arrival.as_nanos() as u64,
                    ),
                    capture: cpal::StreamInstant::from_nanos(
                        CALLBACK_NS + capture.as_nanos() as u64 + if ahead { AHEAD_NS } else { 0 },
                    ),
                },
                frames,
                rate,
            );
            assert!(
                received <= receipt,
                "a packet cannot end after its callback receipt"
            );
            let mut samples = Vec::with_capacity(frames * 2);
            for frame in source_at..source_end {
                samples.extend(pair(frame));
                let destination = (prefix + frame) * 2;
                expected[destination..destination + 2].copy_from_slice(&pair(frame));
            }
            mux.captured_audio(0, &clock, &AudioBlock { samples, received })
                .unwrap();
        }
        source_at = source_end;
    }
    mux.finish(finish).unwrap();
    let mut decoder = AudioDecoder::open(&owned.path, None, rate, 2).unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    drop(decoder);
    (actual, expected)
}

pub(super) fn assert_recording(rate: u32, sizes: &[usize], lost: &[usize], ahead: bool) {
    let (actual, expected) = record(rate, sizes, lost, ahead);
    assert_eq!(actual.len(), expected.len());
    let mismatch = actual.iter().zip(&expected).position(|(a, b)| a != b);
    assert!(
        mismatch.is_none(),
        "{rate} Hz, lost packets {lost:?}, ahead {ahead}: PCM differs at scalar {mismatch:?}; actual/expected {:?}",
        mismatch.map(|index| (actual[index], expected[index]))
    );
}
