//! A freeze region keeps showing its frame in export and in the preview alike, also
//! after the clip is split or changes its speed.

use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use ct_engine::TimelinePlayer;
use ct_engine::export::{ExportError, ExportFrames, ExportJob, ExportKind, export};
use ct_media::{RateControl, VideoDecoder, probe};
use ct_model::effects::FreezeRegion;
use ct_model::{Clip, ClipId, ClipSource, FrameRate, MediaId, MediaItem, Project, Speed, Time};

mod preview;
use preview::Preview;

const RATE: FrameRate = FrameRate::FPS_30;
const SIZE: [u32; 2] = [160, 90];
/// Ramp frames told apart: frame N has luma 16 + 4N up to 235.
const RAMP_FRAMES: i64 = 55;
/// The frame the region shows.
const FROZEN: i64 = 15;
/// Points in the left (frozen) and right (live) half of the picture.
const LEFT: (u32, u32) = (40, 45);
const RIGHT: (u32, u32) = (120, 45);

fn fixture(name: &str, args: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("freeze-fixtures");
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

/// A 2 s gray ramp at 30 fps (lossless): frame N has luma 16 + 4N.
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

/// The gray every ramp frame decodes to.
fn grays() -> &'static [u8] {
    static GRAYS: OnceLock<Vec<u8>> = OnceLock::new();
    GRAYS.get_or_init(|| {
        let mut decoder = VideoDecoder::open(&ramp(), None).unwrap();
        (0..RAMP_FRAMES)
            .map(|n| {
                let frame = decoder.frame_at(RATE.time_of_frame(n)).unwrap().unwrap();
                frame.pixel(80, 45)[0]
            })
            .collect()
    })
}

/// The ramp frame whose gray is nearest to `gray` (one ramp step is 4.7 grays; the
/// export's conversion to YUV and back may be off by up to 2).
fn ramp_frame(gray: u8) -> i64 {
    let (index, distance) = grays()
        .iter()
        .enumerate()
        .map(|(i, g)| (i as i64, g.abs_diff(gray)))
        .min_by_key(|(_, d)| *d)
        .unwrap();
    assert!(distance <= 2, "gray {gray} matches no ramp frame");
    index
}

/// The ramp frames shown at the left and the right point of an RGBA picture.
fn halves(rgba: &[u8], width: u32) -> (i64, i64) {
    let at = |(x, y): (u32, u32)| ramp_frame(rgba[((y * width + x) * 4) as usize]);
    (at(LEFT), at(RIGHT))
}

/// The ramp from 0 to 1.8 s, its left half frozen at frame 15.
fn project() -> (Project, ClipId) {
    let mut p = Project::default();
    p.settings.canvas = SIZE;
    let path = ramp();
    let info = probe(&path).unwrap();
    let length = info.duration;
    p.media.push(MediaItem {
        id: MediaId(1),
        name: "ramp".into(),
        path,
        info,
        cursor: None,
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        RATE.time_of_frame(54),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(length),
    );
    clip.effects.freeze = Some(FreezeRegion {
        rect: [0.0, 0.0, 0.5, 1.0],
        frame: RATE.time_of_frame(FROZEN),
        ..FreezeRegion::default()
    });
    let id = p.timeline.insert_clip(0, clip).unwrap();
    p.timeline.validate().unwrap();
    (p, id)
}

#[test]
fn exported_frames_keep_the_region_frozen() {
    let (p, _) = project();
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("freeze-out")
        .join("frozen.mkv");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&path);
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, RATE.time_of_frame(54)),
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
    match export(&p, &job, None, &AtomicBool::new(false), |_| {}) {
        Ok(()) => {}
        Err(ExportError::Gpu(err)) => {
            eprintln!("skipping: {err}");
            return;
        }
        Err(err) => panic!("export failed: {err}"),
    }
    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    for k in 0..54 {
        let frame = decoder.frame_at(RATE.time_of_frame(k)).unwrap().unwrap();
        assert_eq!(
            halves(&frame.rgba, frame.width),
            (FROZEN, k),
            "output frame {k}"
        );
    }
}

/// Updates the paused player until it shows the frame of its position.
fn wait_ready(player: &mut TimelinePlayer, id: ClipId) {
    let started = Instant::now();
    loop {
        player.update();
        if player.frame(id).is_some() && player.frames_ready() {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn the_paused_preview_shows_the_exported_picture() {
    let (mut p, id) = project();
    let mut player = TimelinePlayer::new(Arc::new(p.clone()), None, || {});
    player.set_max_frame_size(Some((SIZE[0] * 2, SIZE[1] * 2)));
    let mut frames = ExportFrames::new((SIZE[0] * 2, SIZE[1] * 2));
    for k in [3, 15, 40, 20] {
        let t = RATE.time_of_frame(k) + RATE.frame_duration() / 3;
        player.seek(t);
        wait_ready(&mut player, id);
        let preview = player.frame(id).unwrap();
        let exported = frames.frame(&p, id, t).unwrap();
        assert_eq!(halves(&preview.rgba, preview.width), (FROZEN, k));
        assert!(preview.rgba == exported.rgba, "frame {k}");
    }
    // Another frozen frame shows at once.
    let r = p.timeline.find(id).unwrap();
    let region = p.timeline.tracks[r.track].clips[r.index]
        .effects
        .freeze
        .as_mut()
        .unwrap();
    region.frame = RATE.time_of_frame(40);
    player.set_project(Arc::new(p));
    wait_ready(&mut player, id);
    let preview = player.frame(id).unwrap();
    assert_eq!(halves(&preview.rgba, preview.width), (40, 20));
}

#[test]
fn playing_previews_keep_the_region_frozen() {
    let (p, id) = project();
    let mut player = Preview::new(p);
    wait_ready(&mut player, id);
    player.play();
    let mut played = Time::ZERO;
    let mut shown = Vec::new();
    while played < Time::from_millis(500) {
        played += player.tick().1;
        let image = player.frame(id).unwrap();
        let (frozen, live) = halves(&image.rgba, image.width);
        assert_eq!(frozen, FROZEN, "at live frame {live}");
        if shown.last() != Some(&live) {
            shown.push(live);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(shown.len() >= 5, "{shown:?}");
}

#[test]
fn the_region_keeps_its_frame_after_a_split_and_a_speed_change() {
    let (mut p, id) = project();
    let right = p.timeline.split(&[id], RATE.time_of_frame(18)).unwrap()[0];
    p.timeline
        .set_speed(&[right], Speed::from_factor(2.0), Some(RATE))
        .unwrap();
    p.timeline.validate().unwrap();
    let mut frames = ExportFrames::new((SIZE[0] * 2, SIZE[1] * 2));
    // 18 frames at 1×, then 18 more at 2× (36 source frames).
    for k in 0..36 {
        let t = RATE.time_of_frame(k);
        let clip = if k < 18 { id } else { right };
        let image = frames.frame(&p, clip, t).unwrap();
        let live = if k < 18 { k } else { 18 + 2 * (k - 18) };
        assert_eq!(
            halves(&image.rgba, image.width),
            (FROZEN, live),
            "frame {k}"
        );
    }
}
