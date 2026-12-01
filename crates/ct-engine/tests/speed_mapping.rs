//! Clips at other speeds and stills export exactly the media frames their mapping
//! names: output frame `k` of a clip at speed `s` shows media frame
//! `source_in + floor(s · k)`, a still its one frame.

use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;

use ct_engine::export::{ExportError, ExportJob, ExportKind, export, frame_count, render_frame};
use ct_media::{RateControl, VideoDecoder, probe};
use ct_model::{Clip, ClipSource, FrameRate, MediaId, MediaItem, Project, Speed, Time};
use ct_render::headless_device;

const RATE: FrameRate = FrameRate::FPS_30;
const SIZE: [u32; 2] = [160, 90];
/// Ramp frames told apart: frame N has luma 16 + 4N, and video luma ends at 235
/// (frames from 55 on are all white). Neighbouring frames differ by more than the
/// rounding of the export's conversion to YUV and back.
const RAMP_FRAMES: i64 = 55;

fn fixture(name: &str, args: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("speed-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(name);
    if !out.exists() {
        // Tests run in parallel: write to a private file and move it into place, so no
        // test ever opens a half-written fixture.
        let tmp = dir
            .join(format!("tmp-{:?}-{name}", std::thread::current().id()).replace(['(', ')'], ""));
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success());
        if std::fs::rename(&tmp, &out).is_err() {
            // Another test was faster (and may have the file open).
            let _ = std::fs::remove_file(&tmp);
        }
    }
    out
}

/// A 2 s gray ramp at 30 fps (lossless): frame N has luma 16 + 4N. Made once per run,
/// so the tests of this file never open it while another one writes it.
fn ramp() -> PathBuf {
    static RAMP: OnceLock<PathBuf> = OnceLock::new();
    RAMP.get_or_init(|| {
        fixture(
            "ramp4-160.mkv",
            &[
                "-f",
                "lavfi",
                "-i",
                "nullsrc=s=160x90:r=30:d=2,geq=lum='16+N*4':cb=128:cr=128",
                "-c:v",
                "ffv1",
                "-pix_fmt",
                "yuv420p",
            ],
        )
    })
    .clone()
}

/// The gray every ramp frame decodes to (its index encoded in the picture).
fn ramp_grays(path: &Path) -> Vec<u8> {
    let mut decoder = VideoDecoder::open(path, None).unwrap();
    (0..RAMP_FRAMES)
        .map(|n| {
            let frame = decoder.frame_at(RATE.time_of_frame(n)).unwrap().unwrap();
            frame.pixel(80, 45)[0]
        })
        .collect()
}

/// The ramp frame whose gray is nearest to `gray` (one ramp step is 4.7 grays; the
/// export's conversion to YUV and back may be off by up to 2).
fn ramp_frame(grays: &[u8], gray: u8) -> i64 {
    let (index, distance) = grays
        .iter()
        .enumerate()
        .map(|(i, g)| (i as i64, g.abs_diff(gray)))
        .min_by_key(|(_, d)| *d)
        .unwrap();
    assert!(distance <= 2, "gray {gray} matches no ramp frame");
    index
}

/// One clip of the timeline: its speed, the ramp frame it starts with and its length
/// in output frames.
struct Part {
    speed: Speed,
    first: i64,
    frames: i64,
}

impl Part {
    /// The ramp frame shown on output frame `k` of the clip: `first + floor(speed · k)`
    /// in exact integer arithmetic.
    fn expected(&self, k: i64) -> i64 {
        self.first + k * i64::from(self.speed.ppm()) / 1_000_000
    }
}

/// Clips at 2×, 0.5×, 0.1×, 10×, 1.5×, 3×, a still and 1× back to back on one track,
/// each starting on a frame boundary.
fn parts() -> Vec<Part> {
    let part = |factor: f64, first: i64, frames: i64| Part {
        speed: Speed::from_factor(factor),
        first,
        frames,
    };
    vec![
        part(2.0, 0, 15),
        part(0.5, 30, 30),
        part(0.1, 50, 30),
        part(10.0, 0, 6),
        part(1.5, 5, 12),
        part(3.0, 1, 13),
        part(0.0, 37, 15),
        part(1.0, 45, 9),
    ]
}

fn project(ramp: &Path) -> Project {
    let mut p = Project::default();
    p.settings.canvas = SIZE;
    let info = probe(ramp).unwrap();
    let length = info.duration;
    p.media.push(MediaItem {
        id: MediaId(1),
        name: "ramp".into(),
        path: ramp.to_owned(),
        info,
        cursor: None,
        provenance: None,
    });
    let mut at = 0;
    for part in parts() {
        let mut clip = Clip::new(
            RATE.time_of_frame(at),
            RATE.time_of_frame(part.frames),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            },
            RATE.time_of_frame(part.first),
            Some(length),
        );
        clip.speed = part.speed;
        p.timeline.insert_clip(0, clip).unwrap();
        at += part.frames;
    }
    p.timeline.validate().unwrap();
    p
}

/// Output frame index and expected ramp frame for every frame of the timeline.
fn expected_frames() -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let mut at = 0;
    for part in parts() {
        for k in 0..part.frames {
            out.push((at + k, part.expected(k)));
        }
        at += part.frames;
    }
    out
}

#[test]
fn exported_frames_follow_the_speed() {
    let ramp = ramp();
    let grays = ramp_grays(&ramp);
    let p = project(&ramp);
    let total: i64 = parts().iter().map(|part| part.frames).sum();
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("speed-out")
        .join("speeds.mkv");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&path);
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, RATE.time_of_frame(total)),
        size: SIZE,
        frame_rate: RATE,
        kind: ExportKind::Video {
            passes: Default::default(),
            software_fallback: None,
            encoder: "ffv1".into(),
            rate: RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
            audio: None,
        },
        chapters: false,
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    assert_eq!(frame_count(&job), total as u64);
    match export(&p, &job, None, &AtomicBool::new(false), |_| {}) {
        Ok(()) => {}
        Err(ExportError::Gpu(err)) => {
            eprintln!("skipping: {err}");
            return;
        }
        Err(err) => panic!("export failed: {err}"),
    }
    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    for (k, expected) in expected_frames() {
        let frame = decoder.frame_at(RATE.time_of_frame(k)).unwrap().unwrap();
        let shown = ramp_frame(&grays, frame.pixel(80, 45)[0]);
        assert_eq!(shown, expected, "output frame {k}");
    }
}

#[test]
fn rendered_frames_follow_the_speed() {
    // The "export frame" path, at the edges of every clip and in between.
    let ramp = ramp();
    let grays = ramp_grays(&ramp);
    let p = project(&ramp);
    let gpu = match headless_device() {
        Ok(gpu) => gpu,
        Err(err) => {
            eprintln!("skipping: {err}");
            return;
        }
    };
    let frames = expected_frames();
    let mut at = 0;
    for part in parts() {
        let ks = [0, 1, part.frames / 2, part.frames - 1];
        for k in ks {
            let (index, expected) = frames[(at + k) as usize];
            let rgba = render_frame(&p, RATE.time_of_frame(index), SIZE, Some(&gpu)).unwrap();
            let i = ((45 * SIZE[0] + 80) * 4) as usize;
            let shown = ramp_frame(&grays, rgba[i]);
            assert_eq!(shown, expected, "{:?} output frame {k}", part.speed);
        }
        at += part.frames;
    }
}
