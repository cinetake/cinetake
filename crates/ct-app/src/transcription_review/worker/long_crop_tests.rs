//! Actual decode plus real worker ordering, with dummy models and no helper start.
use super::*;
use ct_media::{AudioDecodePolicy, AudioDecoder};
use std::{
    fs,
    process::Command,
    time::{Duration, Instant},
};

struct Inputs {
    directory: Option<tempfile::TempDir>,
}
impl Inputs {
    fn new() -> Self {
        Self {
            directory: Some(
                tempfile::Builder::new()
                    .prefix("ct-p4-long-worker-")
                    .tempdir()
                    .unwrap(),
            ),
        }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.directory.as_ref().unwrap().path().join(name)
    }
    fn source(&self, gap: bool) -> PathBuf {
        let frames = 80_u32 * 16_000;
        let size = frames * 2;
        let mut bytes = Vec::with_capacity(44 + size as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(size + 36).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&16_000_u32.to_le_bytes());
        bytes.extend_from_slice(&32_000_u32.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&size.to_le_bytes());
        for frame in 0..frames {
            let sample: i16 = if frame % 32 < 16 { 4096 } else { -4096 };
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        let source = self.path("full-eighty-seconds.wav");
        fs::write(&source, bytes).unwrap();
        if !gap {
            return source;
        }
        let path = self.path("gap-after-seventy-seconds.mka");
        let mut command = Command::new(crate::ffmpeg_tools::tool("ffmpeg"));
        command
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n", "-i"])
            .arg(&source)
            .args([
                "-map",
                "0:a:0",
                "-af",
                "asetnsamples=n=257:p=0,asetpts='PTS+if(gte(N,1120000),0.125/TB,0)'",
                "-c:a",
                "pcm_s16le",
                "-avoid_negative_ts",
                "disabled",
            ])
            .arg(&path);
        fs::write(self.path("gap.command.txt"), format!("{command:?}\n")).unwrap();
        let output = command.output().unwrap();
        fs::write(self.path("gap.stdout.log"), &output.stdout).unwrap();
        fs::write(self.path("gap.stderr.log"), &output.stderr).unwrap();
        assert!(
            output.status.success(),
            "fixture generation: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        path
    }
}
impl Drop for Inputs {
    fn drop(&mut self) {
        if std::thread::panicking()
            && let Some(dir) = self.directory.take()
        {
            eprintln!("RETAINED_LONG_WORKER={}", dir.keep().display());
        }
    }
}

fn observe(gap: bool) {
    let input = Inputs::new();
    let path = input.source(gap);
    let original = fs::read(&path).unwrap();
    // Establish the late native timing error / true EOF before invoking P4.
    let mut decoder = AudioDecoder::open_with_policy(
        &path,
        Some(0),
        16_000,
        1,
        AudioDecodePolicy::RequireContinuousTiming,
    )
    .unwrap();
    let mut frames = 0_u64;
    loop {
        match decoder.next_chunk() {
            Ok(Some(chunk)) => {
                for (offset, sample) in chunk.samples.iter().enumerate() {
                    let expected = if (frames + offset as u64) % 32 < 16 {
                        0.125
                    } else {
                        -0.125
                    };
                    assert_eq!(*sample, expected);
                }
                frames += chunk.samples.len() as u64;
            }
            Ok(None) => {
                assert!(!gap, "gap fixture unexpectedly reached EOF");
                assert_eq!(frames, 1_280_000);
                assert!(decoder.next_chunk().unwrap().is_none());
                assert_eq!(decoder.timing_evidence().unwrap().output_frames, frames);
                break;
            }
            Err(error) => {
                assert!(gap, "good fixture failed: {error}");
                assert!(
                    (1_120_000..1_120_257).contains(&frames),
                    "late-gap precondition: observed {frames} frames"
                );
                assert!(matches!(
                    error,
                    ct_media::MediaError::AudioIntegrity(ct_media::AudioDecodeFailure::Timing(
                        ct_media::AudioTimingError::TimestampMismatch { .. }
                    ))
                ));
                assert!(
                    decoder.next_chunk().is_err(),
                    "terminal refusal must persist"
                );
                break;
            }
        }
    }
    fs::write(input.path("observed-frames.txt"), frames.to_string()).unwrap();
    let model = input.path("not-a-real-model.bin");
    let vad = input.path("not-a-real-vad.bin");
    fs::write(&model, b"dummy model: hash refusal before helper").unwrap();
    fs::write(&vad, b"dummy VAD: hash refusal before helper").unwrap();
    let request = Request {
        path: path.clone(),
        stream: 0,
        crop: Time::from_millis(1000)..Time::from_millis(2000),
        clock: ClipClock {
            start: Time::ZERO,
            source_in: Time::from_millis(1000),
            duration: Time::from_millis(1000),
            speed_ppm: 1_000_000,
        },
        runtime: RuntimeConfig::installed(model, vad).unwrap(),
        language: Language::English,
        limit: ct_engine::transcription::RequestLimit::Standard60,
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let observed = Arc::clone(&events);
    let mut worker =
        Worker::start_using(request, Arc::new(|| {}), move |request, cancel, publish| {
            run(request, cancel, &|status| {
                observed.lock().unwrap().push(status.clone());
                publish(status);
            })
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while !worker.is_finished() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(worker.retire());
    let events = events.lock().unwrap();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Status::Recognizing)),
        "dummy models must never deliver a helper request"
    );
    if gap {
        assert!(
            matches!(worker.status(), Status::Failed(ref error) if error.contains("audio timestamp")),
            "actual late timing refusal must survive worker mapping: {:?}",
            worker.status()
        );
        assert!(
            !events.iter().any(|event| matches!(event, Status::Starting)),
            "retained crop must not bypass late whole-source validation"
        );
    } else {
        assert!(
            events.iter().any(|event| matches!(event, Status::Starting)),
            "P4_LONG_GOOD_EOF_MUST_REACH_BACKEND_STARTING"
        );
        assert!(
            matches!(worker.status(), Status::Failed(ref error) if error == "cap-generate-model-mismatch" || error == "cap-generate-runtime-missing"),
            "after Starting, only owned dummy-model or missing fixed-helper refusal is expected: {:?}",
            worker.status()
        );
    }
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn actual_long_late_timing_refusal_precedes_worker_backend_start() {
    observe(true);
}
#[test]
fn actual_long_eof_control_reaches_worker_model_admission() {
    observe(false);
}
