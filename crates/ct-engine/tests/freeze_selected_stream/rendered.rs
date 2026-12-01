//! Literal upright pixels exercise the shared GPU preview and encoded output.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use ct_engine::TimelinePlayer;
use ct_engine::composition::build_scene;
use ct_engine::export::{ExportJob, ExportKind, export};
use ct_engine::scene_cache::SceneCache;
use ct_media::{Container, MuxOptions, RateControl, VideoDecoder};
use ct_model::{FrameRate, Time};
use ct_render::{Compositor, RenderTarget};

use super::fixture::Fixture;

struct Output(PathBuf);

impl Drop for Output {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn rotated_second_stream_gpu_preview_matches_decoded_ffv1_export() {
    let fixture = Fixture::new();
    let output = Output(fixture.path.with_file_name("upright-freeze-export.mkv"));
    assert!(!output.0.exists());
    let (mut project, id) = fixture.project(0, 90, false);
    // No upscaling: selected 80x40 stored pixels occupy the entire 40x80 upright
    // canvas. The reviewed top-left half-width/quarter-height region is x<20,y<20.
    project.settings.canvas = [40, 80];
    let before = serde_json::to_vec(&project).unwrap();
    let mut source = VideoDecoder::open(&fixture.path, Some(1)).unwrap();
    let frozen = source.frame_at(Time::from_millis(200)).unwrap().unwrap();
    let frozen_pixel = frozen.pixel(10, 10);
    let gpu = ct_render::headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, [40, 80]);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let mut cache = SceneCache::new();
    let mut player = TimelinePlayer::new(Arc::new(project.clone()), None, || {});
    player.set_max_frame_size(Some((80, 80)));
    let mut previews = Vec::new();
    let mut live_pixels = Vec::new();
    for millis in [600, 700] {
        let at = Time::from_millis(millis);
        let live = source.frame_at(at).unwrap().unwrap();
        let live_pixel = live.pixel(10, 10);
        assert!(live_pixel[0].abs_diff(frozen_pixel[0]) > 30);
        player.seek(at);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            player.update();
            if player.frames_ready() && player.frame(id).is_some() {
                break;
            }
            assert!(Instant::now() < deadline, "GPU preview source timed out");
            std::thread::yield_now();
        }
        let scene = build_scene(&project, at, 1.0, &mut cache, |clip| player.frame(clip));
        compositor.render(&scene, &target);
        let pixels = target.read_rgba(&gpu.device, &gpu.queue);
        check_upright(&pixels, frozen_pixel, live_pixel, 1, "GPU preview");
        previews.push(pixels);
        live_pixels.push(live_pixel);
    }

    let job = ExportJob {
        path: output.0.clone(),
        range: (Time::from_millis(600), Time::from_millis(800)),
        size: [40, 80],
        frame_rate: FrameRate::new(10, 1),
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
        mux: MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let info = ct_media::probe(&output.0).unwrap();
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    assert_eq!(
        info.video[0].rotation, 0,
        "rotation is rendered into pixels"
    );
    let mut encoded = VideoDecoder::open(&output.0, None).unwrap();
    for (index, (preview, live_pixel)) in previews.iter().zip(live_pixels).enumerate() {
        let frame = encoded
            .next_frame()
            .unwrap()
            .expect("encoded selected-stream frame");
        assert_eq!([frame.width, frame.height], [40, 80]);
        assert_eq!(frame.pts, Time::from_millis(index as i64 * 100));
        check_upright(&frame.rgba, frozen_pixel, live_pixel, 2, "decoded FFV1");
        for (x, y) in samples() {
            let start = ((y * 40 + x) * 4) as usize;
            assert!(
                preview[start..start + 4]
                    .iter()
                    .zip(&frame.rgba[start..start + 4])
                    .all(|(a, b)| a.abs_diff(*b) <= 2),
                "upright preview/export mismatch at ({x},{y}), frame {index}"
            );
        }
    }
    assert!(
        encoded.next_frame().unwrap().is_none(),
        "exact two-frame range"
    );
    assert_eq!(serde_json::to_vec(&project).unwrap(), before);
}

fn samples() -> impl Iterator<Item = (u32, u32)> {
    [5, 10, 15, 25, 30, 35]
        .into_iter()
        .flat_map(|x| [5, 10, 15, 25, 40, 60, 75].into_iter().map(move |y| (x, y)))
}

fn check_upright(rgba: &[u8], frozen: [u8; 4], live: [u8; 4], tolerance: u8, route: &str) {
    assert_eq!(rgba.len(), 40 * 80 * 4);
    for (x, y) in samples() {
        let expected = if x < 20 && y < 20 { frozen } else { live };
        let start = ((y * 40 + x) * 4) as usize;
        let actual = &rgba[start..start + 4];
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= tolerance),
            "{route}: upright ({x},{y}) has {actual:?}, expected {expected:?}"
        );
    }
}
