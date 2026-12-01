use std::path::Path;
use std::sync::atomic::AtomicBool;

use ct_engine::export::{ExportJob, ExportKind, render_frame};
use ct_media::{Container, MediaWriter, MuxOptions, RateControl, VideoDecoder, VideoSettings};
use ct_model::{FrameRate, Project, Time};

const SIZE: [u32; 2] = [400, 640];
const FPS: FrameRate = FrameRate::new(12, 1);
const BG: [u8; 4] = [48, 56, 64, 255];
const BORDER: [u8; 4] = [250, 220, 20, 255];

fn source_markers(path: &Path) -> Vec<[u8; 4]> {
    let mut decoder = VideoDecoder::open(path, None).unwrap();
    let mut markers = Vec::new();
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!(frame.pts, Time::from_millis(markers.len() as i64 * 125));
        markers.push(frame.pixel(frame.width / 2, frame.height / 2));
    }
    assert_eq!(markers.len(), 80);
    markers
}

fn pixel(image: &[u8], x: usize, y: usize) -> [u8; 4] {
    // The 360px child canvas is centered in the 400px root canvas.
    let offset = (y * SIZE[0] as usize + x + 20) * 4;
    image[offset..offset + 4].try_into().unwrap()
}

fn check_roles(image: &[u8], n: i64, screen: &[[u8; 4]], camera: &[[u8; 4]]) {
    // Output frame n is sampled at root 1s+n/12s. The trimmed 1.5x
    // group reads child .5s+n/8s. The screen and 1.25x camera start
    // there at source .5s and 1s. Source frames are exactly 125ms apart.
    let screen = screen[4 + n as usize];
    let camera = camera[8 + 5 * n as usize / 4];
    assert_eq!(&image[..4], &BG, "root margin");
    match n {
        0 | 16 => {
            assert_eq!(pixel(image, 180, 320), screen, "PiP screen frame {n}");
            assert_eq!(pixel(image, 295, 509), camera, "PiP camera frame {n}");
            assert_eq!(pixel(image, 254, 467), BG, "camera corner is clipped");
            assert_eq!(pixel(image, 180, 225), BORDER, "screen border survives");
            let [r, g, b, _] = pixel(image, 38, 242);
            assert!(r > 200 && g > 180 && b < 60, "left screen fiducial");
            let [r, g, b, _] = pixel(image, 320, 242);
            assert!(r < 80 && g > 180 && b < 100, "right screen fiducial");
            let shadow = pixel(image, 180, 423);
            assert!(
                shadow[..3]
                    .iter()
                    .zip(BG)
                    .all(|(&channel, bg)| channel < bg),
                "screen shadow below the picture: {shadow:?}"
            );
        }
        17 => {
            // At 1/4 of the transition EaseInOut moves the screen 1/16
            // of the way up. Its top is about 214px (linear would be 185px).
            assert_eq!(pixel(image, 180, 200), BG, "eased boundary");
            assert_eq!(pixel(image, 180, 216), BORDER, "screen has moved up");
            assert_eq!(pixel(image, 180, 310), screen, "transition screen frame");
            assert_eq!(pixel(image, 287, 507), camera, "transition camera frame");
        }
        20 | 32 => {
            assert_eq!(pixel(image, 180, 166), screen, "top screen frame {n}");
            assert_eq!(pixel(image, 180, 474), camera, "bottom camera frame {n}");
            assert_eq!(pixel(image, 36, 332), BG, "large circle corner");
        }
        36 | 47 => {
            assert_eq!(pixel(image, 180, 320), camera, "camera-only frame {n}");
            assert_eq!(pixel(image, 180, 120), BG, "screen is hidden");
            assert_eq!(pixel(image, 18, 160), BG, "camera-only circle corner");
        }
        _ => unreachable!(),
    }
}

pub(super) fn verify(project: &Project, directory: &Path) {
    assert_eq!(project.settings.canvas, SIZE);
    let screen = source_markers(&directory.join("portrait-screen.mkv"));
    let camera = source_markers(&directory.join("portrait-camera.mkv"));
    let path = directory.join("timed-layout-portrait.mkv");
    let range = (Time::from_seconds(1.0), Time::from_seconds(5.0));
    let job = ExportJob {
        path: path.clone(),
        range,
        size: SIZE,
        frame_rate: FPS,
        mux: MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        chapters: false,
        kind: ExportKind::Video {
            encoder: "ffv1".into(),
            rate: RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
            audio: None,
            passes: Default::default(),
            software_fallback: None,
        },
        mark_synthetic: true,
    };
    ct_app::export_presets::export_new_file(project, &job, &AtomicBool::new(false), |_| {})
        .unwrap();

    // Encode the independently rendered frames with the same format conversion
    // so FFV1's negotiated chroma layout cannot masquerade as layout drift.
    let reference_path = directory.join("timed-layout-portrait-reference.mkv");
    let settings = VideoSettings {
        encoder: "ffv1".into(),
        width: SIZE[0],
        height: SIZE[1],
        frame_rate: FPS,
        rate: RateControl::Quality(0),
        preset: None,
        keyframe_interval: None,
    };
    let mut writer = MediaWriter::create(&reference_path, Some(&settings), None, &[]).unwrap();
    let gpu = ct_render::headless_device().unwrap();
    let samples = [0, 16, 17, 20, 32, 36, 47];
    for n in samples {
        let time = range.0 + FPS.time_of_frame(n);
        let image = render_frame(project, time, SIZE, Some(&gpu)).unwrap();
        check_roles(&image, n, &screen, &camera);
        writer.write_video(&image, SIZE[0], SIZE[1]).unwrap();
    }
    writer.finish().unwrap();

    let mut actual = VideoDecoder::open(&path, None).unwrap();
    let mut reference = VideoDecoder::open(&reference_path, None).unwrap();
    for n in 0..48 {
        let frame = actual
            .next_frame()
            .unwrap()
            .expect("complete four-second export");
        assert_eq!([frame.width, frame.height], SIZE);
        // Matroska timestamps are rounded to the nearest millisecond.
        assert_eq!(frame.pts, Time::from_millis((1000 * n + 6) / 12));
        if samples.contains(&n) {
            let expected = reference.next_frame().unwrap().unwrap();
            assert!(
                frame.rgba == expected.rgba,
                "encoded frame {n} differs from the encoded frame-render reference"
            );
        }
    }
    assert!(actual.next_frame().unwrap().is_none());
    assert!(reference.next_frame().unwrap().is_none());
}
