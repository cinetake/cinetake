//! Device frames, procedural backgrounds and the watermark: scene geometry, rendered
//! frames and an export.

use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use ct_engine::composition::{build_scene, scale_scene};
use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
use ct_engine::scene_cache::SceneCache;
use ct_media::{RateControl, VideoDecoder};
use ct_model::effects::{DeviceFrame, DeviceKind};
use ct_model::project::{Anchor, Watermark};
use ct_model::{
    Background, BackgroundKind, Clip, ClipId, ClipSource, FrameRate, MediaId, MediaItem, Project,
    Time,
};
use ct_render::{ImageData, Layer, LayerContent, ProceduralKind};

/// The fixture `name`, made by FFmpeg with `args` the first time. A fixture is never
/// replaced once it exists: tests that run at the same time use the same file, and
/// the watermark cache reloads a file whose modification time changes.
fn fixture(name: &str, args: &[&str]) -> PathBuf {
    // Tests run in parallel threads: one makes the file, the others wait for it.
    static MAKING: Mutex<()> = Mutex::new(());
    let _making = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("scene-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(name);
    if !out.exists() {
        // Other test processes may be making it too: write a private file and link it
        // into place, keeping a file that is there already.
        let tmp = dir.join(format!("tmp-{}-{name}", std::process::id()));
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success());
        match std::fs::hard_link(&tmp, &out) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => panic!("{}: {err}", out.display()),
        }
        let _ = std::fs::remove_file(&tmp);
    }
    out
}

#[test]
fn fixtures_made_at_the_same_time_are_made_once() {
    let name = "race-check.png";
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("scene-fixtures")
        .join(name);
    let _ = std::fs::remove_file(&path);
    let args = [
        "-f",
        "lavfi",
        "-i",
        "color=c=blue:s=16x16",
        "-frames:v",
        "1",
    ];
    // Every caller sees the same file, with the modification time it got when made.
    let seen: Vec<_> = std::thread::scope(|scope| {
        let callers: Vec<_> = (0..6)
            .map(|_| {
                scope.spawn(|| {
                    let made = fixture(name, &args);
                    std::fs::metadata(made).unwrap().modified().unwrap()
                })
            })
            .collect();
        callers.into_iter().map(|c| c.join().unwrap()).collect()
    });
    let last = std::fs::metadata(&path).unwrap().modified().unwrap();
    assert!(seen.iter().all(|&m| m == last), "{seen:?} then {last:?}");
}

/// A 64×32 opaque red picture.
fn red_logo() -> PathBuf {
    fixture(
        "red-logo.png",
        &["-f", "lavfi", "-i", "color=c=red:s=64x32", "-frames:v", "1"],
    )
}

fn color_clip(start: f64, seconds: f64, rgba: [u8; 4]) -> Clip {
    Clip::new(
        Time::from_seconds(start),
        Time::from_seconds(seconds),
        ClipSource::Color(rgba),
        Time::ZERO,
        None,
    )
}

fn clip_mut(p: &mut Project, id: ClipId) -> &mut Clip {
    let r = p.timeline.find(id).unwrap();
    &mut p.timeline.tracks[r.track].clips[r.index]
}

fn close(a: [f32; 2], b: [f32; 2], tolerance: f32) -> bool {
    (a[0] - b[0]).abs() < tolerance && (a[1] - b[1]).abs() < tolerance
}

fn image(layer: &Layer) -> &ImageData {
    match &layer.content {
        LayerContent::Image(image) | LayerContent::PremultipliedImage(image) => image,
        other => panic!("image layer expected: {other:?}"),
    }
}

/// Premultiplied pixel of a layer image at its unit-square position `uv`.
fn texel(image: &ImageData, [u, v]: [f32; 2]) -> [u8; 4] {
    let x = ((u * image.width as f32) as u32).min(image.width - 1);
    let y = ((v * image.height as f32) as u32).min(image.height - 1);
    let i = ((y * image.width + x) * 4) as usize;
    [
        image.rgba[i],
        image.rgba[i + 1],
        image.rgba[i + 2],
        image.rgba[i + 3],
    ]
}

/// A white clip at half size, turned by 20°, with a cropped left edge, in a frame.
fn framed_project(kind: DeviceKind) -> (Project, ClipId) {
    let mut p = Project::default();
    let id = p
        .timeline
        .insert_clip(0, color_clip(0.0, 5.0, [255, 255, 255, 255]))
        .unwrap();
    let clip = clip_mut(&mut p, id);
    clip.transform.scale.value = 0.5;
    clip.transform.rotation.value = 20.0;
    clip.transform.opacity.value = 0.8;
    clip.transform.crop = ct_model::Animatable::constant([0.1, 0.0, 0.0, 0.0]);
    clip.effects.device_frame = Some(DeviceFrame { kind, light: false });
    (p, id)
}

#[test]
fn device_frames_surround_the_clip_exactly() {
    for kind in DeviceKind::ALL {
        let (p, _) = framed_project(kind);
        let scene = build_scene(
            &p,
            Time::from_seconds(1.0),
            1.0,
            &mut SceneCache::new(),
            |_| None,
        );
        let [clip, frame] = &scene.layers[..] else {
            panic!("clip and frame: {:#?}", scene.layers);
        };
        // They fade together, as one picture.
        assert_eq!((frame.opacity, clip.opacity), (1.0, 1.0), "{kind:?}");
        assert_eq!(frame.group, clip.group);
        assert!((frame.group.unwrap().opacity - 0.8).abs() < 1e-6);
        // Same rotation.
        let angle = |l: &Layer| l.transform.b.atan2(l.transform.a).to_degrees();
        assert!((angle(frame) - 20.0).abs() < 1e-3 && (angle(clip) - 20.0).abs() < 1e-3);

        // The clip's corners sit on whole pixels of the frame image: the corners of
        // its transparent screen, with the drawn device around them.
        let image = image(frame);
        let corners = clip.transform.corners();
        let inward = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];
        for (corner, dir) in corners.iter().zip(inward) {
            let [u, v] = frame.transform.invert(*corner).unwrap();
            let (x, y) = (u * image.width as f32, v * image.height as f32);
            assert!(
                (x - x.round()).abs() < 0.02 && (y - y.round()).abs() < 0.02,
                "{kind:?}: clip corner at ({x}, {y}) in the frame image"
            );
            let at = |d: f32| {
                texel(
                    image,
                    [
                        (x + dir[0] * d) / image.width as f32,
                        (y + dir[1] * d) / image.height as f32,
                    ],
                )
            };
            // Every design covers the clip's corner pixel; phones and tablets round
            // the screen's corner off, and a browser window's border is thin.
            assert_eq!(at(-0.7)[3], 255, "{kind:?}: device outside the corner");
            if !matches!(kind, DeviceKind::Phone | DeviceKind::Tablet) {
                assert_eq!(at(2.5)[3], 0, "{kind:?}: screen inside the corner");
            }
            if matches!(kind, DeviceKind::Laptop | DeviceKind::Monitor) {
                assert_eq!(at(-2.5)[3], 255, "{kind:?}: bezel outside the corner");
            }
        }
        let center = frame
            .transform
            .invert(clip.transform.apply(0.5, 0.5))
            .unwrap();
        assert_eq!(texel(image, center)[3], 0, "{kind:?}: screen in the middle");

        // Output scaling keeps them together.
        let scaled = scale_scene(scene.clone(), [960, 540]);
        let [clip, frame] = &scaled.layers[..] else {
            unreachable!()
        };
        let corner = frame
            .transform
            .invert(clip.transform.apply(0.0, 0.0))
            .unwrap();
        let original = scene.layers[1]
            .transform
            .invert(scene.layers[0].transform.apply(0.0, 0.0))
            .unwrap();
        assert!(close(corner, original, 1e-4));
    }
}

#[test]
fn zooms_reuse_frame_images_and_wipes_leave_the_frame_whole() {
    use ct_model::timeline::Edge;
    use ct_model::transition::{Direction, Transition, TransitionKind};
    let (mut p, id) = framed_project(DeviceKind::Laptop);
    let mut cache = SceneCache::new();
    let frame_at = |p: &Project, scale: f32, cache: &mut SceneCache| {
        let mut p = p.clone();
        clip_mut(&mut p, id).transform.scale.value = scale;
        let scene = build_scene(&p, Time::from_seconds(2.0), 1.0, cache, |_| None);
        scene.layers[1].clone()
    };
    // Both within the quarter octave above 0.42.
    let first = image(&frame_at(&p, 0.45, &mut cache)).clone();
    let nearby = image(&frame_at(&p, 0.48, &mut cache)).clone();
    assert_eq!(
        (nearby.key, nearby.serial),
        (first.key, first.serial),
        "same step"
    );
    let larger = image(&frame_at(&p, 1.0, &mut cache)).clone();
    assert_ne!(larger.serial, first.serial);
    assert!(larger.width > first.width);
    // Two clips with the same frame and size share one image.
    p.timeline.add_track(1);
    p.timeline
        .insert_clip(1, {
            let mut c = color_clip(0.0, 5.0, [0, 0, 0, 255]);
            c.transform = p.timeline.clip(id).unwrap().transform.clone();
            c.effects = p.timeline.clip(id).unwrap().effects.clone();
            c
        })
        .unwrap();
    let scene = build_scene(&p, Time::from_seconds(2.0), 1.0, &mut cache, |_| None);
    assert_eq!(scene.layers.len(), 4);
    assert_eq!(
        image(&scene.layers[1]).serial,
        image(&scene.layers[3]).serial
    );

    // A wipe cuts the clip but not the device around it.
    let (mut p, id) = framed_project(DeviceKind::Laptop);
    let still = build_scene(
        &p,
        Time::from_seconds(0.5),
        1.0,
        &mut SceneCache::new(),
        |_| None,
    );
    let wipe = Transition {
        easing: None,
        kind: TransitionKind::Wipe(Direction::Right),
        duration: Time::from_seconds(1.0),
    };
    p.timeline
        .set_transition(id, Edge::Start, Some(wipe))
        .unwrap();
    let wiped = build_scene(
        &p,
        Time::from_seconds(0.5),
        1.0,
        &mut SceneCache::new(),
        |_| None,
    );
    assert_ne!(wiped.layers[0].uv, still.layers[0].uv, "the clip is wiped");
    assert_eq!(wiped.layers[1].transform, still.layers[1].transform);
    assert_eq!(wiped.layers[1].uv, Layer::FULL_UV);
}

/// A full-canvas Flow background on track 0 and a white clip at 60 % in a dark laptop
/// on track 1: the screen covers 384..1536 × 216..864 of the 1920 × 1080 canvas.
fn laptop_over_background() -> (Project, ClipId, ClipId) {
    let mut p = Project::default();
    let bg = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(5.0),
                ClipSource::Background(Background::new(BackgroundKind::Flow)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p.timeline.add_track(1);
    let mut screen = color_clip(0.0, 5.0, [255, 255, 255, 255]);
    screen.transform.scale.value = 0.6;
    screen.effects.device_frame = Some(DeviceFrame::default());
    let framed = p.timeline.insert_clip(1, screen).unwrap();
    (p, bg, framed)
}

#[test]
fn the_whole_device_selects_its_clip() {
    use ct_engine::composition::{frame_rect, hit_test, placement};
    let (p, bg, framed) = laptop_over_background();
    let t = Time::from_seconds(1.0);
    // The screen, the deck below it and the bezel above it.
    for point in [[960.0, 540.0], [960.0, 900.0], [960.0, 200.0]] {
        assert_eq!(hit_test(&p, t, point), Some(framed), "at {point:?}");
    }
    assert_eq!(
        hit_test(&p, t, [100.0, 100.0]),
        Some(bg),
        "beside the device"
    );
    assert_eq!(hit_test(&p, t, [960.0, 1000.0]), Some(bg), "below it");
    // The handles go around the device (its outline is about 276..1644 × 179..927).
    let clip = p.timeline.clip(framed).unwrap();
    let pl = placement(&p, clip, 1, t).unwrap();
    let [tl, _, br, _] = frame_rect(&p, &pl).unwrap().corners();
    assert!(
        close(tl, [277.5, 180.4], 1.0) && close(br, [1642.5, 925.6], 1.0),
        "{tl:?} {br:?}"
    );
    let bg_clip = p.timeline.clip(bg).unwrap();
    assert!(frame_rect(&p, &placement(&p, bg_clip, 0, t).unwrap()).is_none());
}

/// Renders `p` at 1 s into `size`; `None` (skipped) without a GPU.
fn render(p: &Project, size: [u32; 2]) -> Option<Vec<u8>> {
    match render_frame(p, Time::from_seconds(1.0), size, None) {
        Ok(rgba) => Some(rgba),
        Err(err) => {
            eprintln!("skipping: {err}");
            None
        }
    }
}

fn pixel(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
    let i = (y * width + x) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

#[test]
fn devices_cast_the_shadow_and_glow_of_their_clip() {
    use ct_model::effects::{DropShadow, Glow};
    // On a grey canvas, without the background.
    let (mut p, bg, framed) = laptop_over_background();
    p.timeline.delete_clips(&[bg]).unwrap();
    p.settings.background = [128, 128, 128, 255];
    let Some(plain) = render(&p, [960, 540]) else {
        return;
    };
    clip_mut(&mut p, framed).effects.shadow = Some(DropShadow::default());
    let shadow = render(&p, [960, 540]).unwrap();
    clip_mut(&mut p, framed).effects.shadow = None;
    clip_mut(&mut p, framed).effects.glow = Some(Glow::default());
    let glow = render(&p, [960, 540]).unwrap();
    let px = |rgba: &[u8], x, y| pixel(rgba, 960, x, y);

    // The deck ends at y 925.6 on the canvas (462.8 here): the shadow falls below it,
    // the glow shines beside the lid (its left edge is at 361.3, 180.7 here).
    let below = px(&shadow, 480, 467);
    assert!(
        below[0] < 110 && px(&plain, 480, 467) == [128; 3],
        "shadow below the device: {below:?}"
    );
    let beside = px(&glow, 178, 270);
    assert!(
        beside[0] > 150 && beside[0] > beside[2] + 40,
        "glow beside the device: {beside:?}"
    );
    assert_eq!(px(&plain, 178, 270), [128; 3]);
    // Neither shows on the screen, not even next to the bezel.
    for (x, y) in [(480, 270), (194, 110), (765, 428)] {
        assert_eq!(px(&shadow, x, y), [255; 3], "shadow at {x},{y}");
        assert_eq!(px(&glow, x, y), [255; 3], "glow at {x},{y}");
    }
}

#[test]
fn rounded_corners_round_the_device_screen() {
    use ct_model::effects::RoundedCorners;
    // A dark blue screen on a white canvas: the corner of a square screen opening
    // would show the canvas through the clip's rounded corner.
    let (mut p, bg, framed) = laptop_over_background();
    p.timeline.delete_clips(&[bg]).unwrap();
    p.settings.background = [255, 255, 255, 255];
    clip_mut(&mut p, framed).source = ClipSource::Color([20, 20, 120, 255]);
    clip_mut(&mut p, framed).effects.corners = Some(RoundedCorners { radius: 24.0 });
    let Some(rgba) = render(&p, [1920, 1080]) else {
        return;
    };
    let px = |x, y| pixel(&rgba, 1920, x, y);
    for (x, y) in [(385, 217), (386, 218), (1534, 862)] {
        let corner = px(x, y);
        assert!(
            corner.iter().all(|&v| v < 40),
            "bezel in the screen's corner at {x},{y}: {corner:?}"
        );
    }
    assert_eq!(px(960, 540), [20, 20, 120], "the screen");
    assert_eq!(px(400, 220), [20, 20, 120], "along its edge");
}

#[test]
fn fading_devices_hide_the_clip_corners() {
    // A white clip at half opacity in a dark phone on black: the phone rounds the
    // screen, and the clip's square corners must not show through the bezel.
    let mut p = Project::default();
    p.settings.canvas = [320, 180];
    p.settings.background = [0, 0, 0, 255];
    let id = p
        .timeline
        .insert_clip(0, color_clip(0.0, 5.0, [255, 255, 255, 255]))
        .unwrap();
    {
        let clip = clip_mut(&mut p, id);
        clip.transform.scale.value = 0.5;
        clip.transform.opacity.value = 0.5;
        clip.effects.device_frame = Some(DeviceFrame {
            kind: DeviceKind::Phone,
            light: false,
        });
    }
    let Some(rgba) = render(&p, [640, 360]) else {
        return;
    };
    // The screen covers 160..480 × 90..270 here, its corners rounded by 12.6 px; the
    // bezel is 8 px wide. The clip and the device fade as one picture, so neither the
    // clip's corners nor the pixel along the screen's edge that the bezel overlaps (so
    // that no seam shows at full opacity) show through the bezel.
    let px = |x, y| pixel(&rgba, 640, x, y);
    let bezel = px(320, 86);
    assert!(
        bezel.iter().all(|&v| v <= 8),
        "half of a dark bezel: {bezel:?}"
    );
    let edges = [(160, 180), (479, 180), (320, 90), (320, 269)];
    for (x, y) in [(161, 91), (162, 92), (161, 95), (478, 268), (477, 267)]
        .into_iter()
        .chain(edges)
    {
        let corner = px(x, y);
        assert!(
            (0..3).all(|c| corner[c].abs_diff(bezel[c]) <= 3),
            "corner or edge {x},{y}: {corner:?}, bezel {bezel:?}"
        );
    }
    assert!(
        px(320, 180)[0].abs_diff(128) <= 2,
        "half of the white screen"
    );
}

#[test]
fn devices_with_a_shadow_fade_like_without() {
    use ct_model::effects::DropShadow;
    // A light phone at half opacity on black. Its shadow falls far below; the bezel
    // above the screen is as opaque as without the shadow, which does not show through
    // it.
    let mut p = Project::default();
    p.settings.canvas = [320, 180];
    p.settings.background = [0, 0, 0, 255];
    let id = p
        .timeline
        .insert_clip(0, color_clip(0.0, 5.0, [255, 255, 255, 255]))
        .unwrap();
    {
        let clip = clip_mut(&mut p, id);
        clip.transform.scale.value = 0.5;
        clip.transform.opacity.value = 0.5;
        clip.effects.device_frame = Some(DeviceFrame {
            kind: DeviceKind::Phone,
            light: true,
        });
    }
    let Some(plain) = render(&p, [640, 360]) else {
        return;
    };
    // Half-transparent red, 160 px down here.
    clip_mut(&mut p, id).effects.shadow = Some(DropShadow {
        color: [255, 0, 0, 128],
        offset: [0.0, 160.0],
        blur: 4.0,
    });
    let shadow = render(&p, [640, 360]).unwrap();
    let (a, b) = (pixel(&plain, 640, 320, 86), pixel(&shadow, 640, 320, 86));
    assert!(a[0] > 100, "half of a light bezel: {a:?}");
    assert!((0..3).all(|c| a[c].abs_diff(b[c]) <= 3), "{a:?} vs {b:?}");
    // The shadow of the bezel left of the screen (152..160 here), at the clip's
    // opacity: 0.5 × 0.5 of red.
    let red = pixel(&shadow, 640, 156, 330);
    assert!(red[0].abs_diff(64) <= 10 && red[2] <= 4, "{red:?}");
}

/// Renders `p` at `seconds` into `size`; `None` (skipped) without a GPU.
fn render_at(p: &Project, seconds: f64, size: [u32; 2]) -> Option<Vec<u8>> {
    match render_frame(p, Time::from_seconds(seconds), size, None) {
        Ok(rgba) => Some(rgba),
        Err(err) => {
            eprintln!("skipping: {err}");
            None
        }
    }
}

/// A red clip (0 to 2 s) and a blue one (2 to 4 s) on grey, both at 60 % in a dark
/// laptop, with a wipe to the right between them: at 2 s the blue one covers the left
/// half of the screen (384..1536 × 216..864 of the 1920 × 1080 canvas), and the red one
/// shows through the rest.
fn wipe_between_laptops() -> (Project, [ClipId; 2]) {
    use ct_model::timeline::Edge;
    use ct_model::transition::{Direction, Transition, TransitionKind};
    let mut p = Project::default();
    p.settings.background = [128, 128, 128, 255];
    let ids = [(0.0, [200, 40, 40, 255]), (2.0, [40, 40, 200, 255])].map(|(start, rgba)| {
        let mut clip = color_clip(start, 2.0, rgba);
        clip.transform.scale.value = 0.6;
        clip.effects.device_frame = Some(DeviceFrame::default());
        p.timeline.insert_clip(0, clip).unwrap()
    });
    let wipe = Transition {
        easing: None,
        kind: TransitionKind::Wipe(Direction::Right),
        duration: Time::from_seconds(1.0),
    };
    p.timeline
        .set_transition(ids[1], Edge::Start, Some(wipe))
        .unwrap();
    (p, ids)
}

#[test]
fn shadows_and_glows_leave_the_screen_to_what_shows_through_it() {
    use ct_model::effects::{DropShadow, Glow, Mask};
    let (mut p, ids) = wipe_between_laptops();
    let Some(plain) = render_at(&p, 2.0, [1920, 1080]) else {
        return;
    };
    let px = |rgba: &[u8], x, y| pixel(rgba, 1920, x, y);
    // Inside the screen next to the bezel, where the blue clip is wiped away.
    let inside = [(1250, 219), (1532, 540), (1250, 861), (1533, 219)];
    let red = [200, 40, 40];
    for (x, y) in inside {
        assert_eq!(px(&plain, x, y), red, "the red clip at {x},{y}");
    }
    let effects = [
        ("shadow", Some(DropShadow::default()), None),
        ("glow", None, Some(Glow::default())),
    ];
    for (name, shadow, glow) in effects {
        for id in ids {
            let clip = clip_mut(&mut p, id);
            clip.effects.shadow = shadow;
            clip.effects.glow = glow;
        }
        let rgba = render_at(&p, 2.0, [1920, 1080]).unwrap();
        for (x, y) in inside {
            assert_eq!(px(&rgba, x, y), red, "{name} at {x},{y}");
        }
        // Around the device: beside the lid, below the deck.
        let around = [px(&rgba, 356, 540), px(&rgba, 960, 934)];
        assert_ne!(
            around,
            [px(&plain, 356, 540), px(&plain, 960, 934)],
            "{name} around the device"
        );
    }

    // A clip masked to its left half: the canvas shows in the right half of the screen.
    let (mut p, bg, framed) = laptop_over_background();
    p.timeline.delete_clips(&[bg]).unwrap();
    p.settings.background = [128, 128, 128, 255];
    clip_mut(&mut p, framed).effects.mask = Some(Mask {
        rect: [0.0, 0.0, 0.5, 1.0],
        ..Mask::default()
    });
    for (name, shadow, glow) in [
        ("shadow", Some(DropShadow::default()), None),
        ("glow", None, Some(Glow::default())),
    ] {
        let clip = clip_mut(&mut p, framed);
        clip.effects.shadow = shadow;
        clip.effects.glow = glow;
        let rgba = render_at(&p, 1.0, [1920, 1080]).unwrap();
        for (x, y) in [(1250, 220), (1530, 540), (1250, 860), (961, 540)] {
            assert_eq!(px(&rgba, x, y), [128; 3], "{name} at {x},{y}");
        }
        assert_eq!(px(&rgba, 700, 540), [255; 3], "{name}: the clip");
    }
}

/// Brightest red beside the left edge at `x` of what is drawn at mid height of `rgba`
/// (1920 wide): the peak of a glow.
fn glow_peak(rgba: &[u8], x: f32) -> u8 {
    let edge = x.floor() as usize;
    (edge - 60..edge)
        .map(|x| pixel(rgba, 1920, x, 540)[0])
        .max()
        .unwrap()
}

#[test]
fn fading_devices_glow_like_fading_clips() {
    use ct_engine::composition::{frame_rect, placement};
    use ct_model::effects::Glow;
    for kind in [DeviceKind::Monitor, DeviceKind::Phone] {
        // A white clip at 60 % on dark grey, with the default glow.
        let mut p = Project::default();
        p.settings.background = [40, 40, 40, 255];
        let id = p
            .timeline
            .insert_clip(0, color_clip(0.0, 5.0, [255, 255, 255, 255]))
            .unwrap();
        clip_mut(&mut p, id).transform.scale.value = 0.6;
        clip_mut(&mut p, id).effects.glow = Some(Glow::default());
        let peak = |p: &Project, opacity: f32| {
            let mut p = p.clone();
            clip_mut(&mut p, id).transform.opacity.value = opacity;
            let pl = placement(&p, p.timeline.clip(id).unwrap(), 0, Time::ZERO).unwrap();
            let left = frame_rect(&p, &pl).unwrap_or(pl.transform).apply(0.0, 0.5)[0];
            render_at(&p, 1.0, [1920, 1080]).map(|rgba| glow_peak(&rgba, left))
        };
        let Some(clip_full) = peak(&p, 1.0) else {
            return;
        };
        let clip_half = peak(&p, 0.5).unwrap();
        clip_mut(&mut p, id).effects.device_frame = Some(DeviceFrame { kind, light: false });
        let device_full = peak(&p, 1.0).unwrap();
        let device_half = peak(&p, 0.5).unwrap();
        eprintln!("{kind:?}: clip {clip_full} {clip_half}, device {device_full} {device_half}");
        // At full opacity the device glows like the clip alone. Half way through a fade
        // the glow is half as strong, like the clip's.
        assert!(device_full.abs_diff(clip_full) <= 10, "{kind:?}");
        let half = |full: u8| 40.0 + (full as f32 - 40.0) / 2.0;
        assert!(
            (device_half as f32 - half(device_full)).abs() <= 3.0,
            "{kind:?}: {device_half} at half of {device_full}"
        );
        assert!(
            device_half.abs_diff(clip_half) <= 8,
            "{kind:?}: {device_half} vs {clip_half}"
        );
    }
}

#[test]
fn background_clips_are_procedural_and_carry_on_across_splits() {
    let mut p = Project::default();
    let bg = Background {
        colors: [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 128]],
        speed: 0.5,
        scale: 2.0,
        angle: 45.0,
        ..Background::new(BackgroundKind::Waves)
    };
    let clip = Clip::new(
        Time::from_seconds(2.0),
        Time::from_seconds(5.0),
        ClipSource::Background(bg),
        Time::ZERO,
        None,
    );
    let id = p.timeline.insert_clip(0, clip).unwrap();
    let content = |p: &Project, t: f64| {
        let scene = build_scene(
            p,
            Time::from_seconds(t),
            1.0,
            &mut SceneCache::new(),
            |_| None,
        );
        let [layer] = &scene.layers[..] else {
            panic!("one layer: {:#?}", scene.layers);
        };
        let [tl, _, br, _] = layer.transform.corners();
        assert!(close(tl, [0.0, 0.0], 0.01) && close(br, [1920.0, 1080.0], 0.01));
        match scale_scene(scene, [640, 360]).layers[0].content {
            LayerContent::Procedural(content) => content,
            ref other => panic!("procedural content expected: {other:?}"),
        }
    };
    let c = content(&p, 3.5);
    assert_eq!(c.kind, ProceduralKind::Waves);
    assert!((c.time - 1.5).abs() < 1e-6, "clip time: {}", c.time);
    assert_eq!((c.speed, c.scale, c.angle), (0.5, 2.0, 45.0));
    assert_eq!(c.colors[0], [1.0, 0.0, 0.0, 1.0]);
    assert!((c.colors[2][3] - 128.0 / 255.0).abs() < 1e-6);
    // Splitting keeps the animation going where it was.
    p.timeline.split(&[id], Time::from_seconds(5.0)).unwrap();
    let c = content(&p, 6.0);
    assert!((c.time - 4.0).abs() < 1e-5, "{}", c.time);
}

#[test]
fn the_watermark_is_the_top_layer() {
    let logo = red_logo();
    let mut p = Project::default();
    p.timeline
        .insert_clip(0, color_clip(0.0, 5.0, [0, 0, 255, 255]))
        .unwrap();
    p.settings.watermark = Some(Watermark {
        path: logo.clone(),
        anchor: Anchor::TopRight,
        size: 0.25,
        opacity: 0.5,
        margin: 40.0,
        enabled: true,
    });
    let mut cache = SceneCache::new();
    let scene = build_scene(&p, Time::from_seconds(1.0), 0.5, &mut cache, |_| None);
    let [_, watermark] = &scene.layers[..] else {
        panic!("clip and watermark: {:#?}", scene.layers);
    };
    // A quarter of the canvas wide (480 × 240), 40 px from the top right corner.
    let [tl, _, br, _] = watermark.transform.corners();
    assert!(
        close(tl, [1400.0, 40.0], 0.01) && close(br, [1880.0, 280.0], 0.01),
        "{tl:?} {br:?}"
    );
    assert_eq!(watermark.opacity, 0.5);
    // Decoded near the shown size: 240 px at half scale; the picture is only 64 px.
    let first = image(watermark).clone();
    assert_eq!((first.width, first.height), (64, 32));
    let again = build_scene(&p, Time::from_seconds(2.0), 0.5, &mut cache, |_| None);
    assert_eq!(image(&again.layers[1]).serial, first.serial, "loaded once");

    // Switched off, or a file that went missing: no watermark, no error.
    p.settings.watermark.as_mut().unwrap().enabled = false;
    assert_eq!(
        build_scene(&p, Time::ZERO, 1.0, &mut cache, |_| None)
            .layers
            .len(),
        1
    );
    let watermark = p.settings.watermark.as_mut().unwrap();
    watermark.enabled = true;
    watermark.path = logo.with_file_name("moved away.png");
    assert_eq!(
        build_scene(&p, Time::ZERO, 1.0, &mut cache, |_| None)
            .layers
            .len(),
        1
    );

    // Transparency of the picture is kept (premultiplied alpha), and large pictures
    // are scaled to about the size they are shown.
    let translucent = fixture(
        "translucent-logo.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=white@0.5:s=1600x800,format=rgba",
            "-frames:v",
            "1",
        ],
    );
    p.settings.watermark.as_mut().unwrap().path = translucent;
    let scene = build_scene(&p, Time::ZERO, 0.5, &mut cache, |_| None);
    let decoded = image(&scene.layers[1]);
    assert!(
        decoded.width >= 240 && decoded.width <= 290,
        "{} px for 240 shown",
        decoded.width
    );
    assert!(matches!(
        scene.layers[1].content,
        LayerContent::PremultipliedImage(_)
    ));
    let alpha = decoded.rgba[3];
    assert!(alpha.abs_diff(128) <= 2, "alpha {alpha}");
    assert_eq!(decoded.rgba[0], alpha, "premultiplied white");
}

/// A 1600×800 white disc with a hard edge on transparent black: the usual logo,
/// always shown much smaller than it is.
fn disc_logo() -> PathBuf {
    fixture(
        "disc-logo.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=black@0:s=1600x800,format=rgba,\
             geq=r='255*lt(hypot(X-800\\,Y-400)\\,380)':g='255*lt(hypot(X-800\\,Y-400)\\,380)':\
             b='255*lt(hypot(X-800\\,Y-400)\\,380)':a='255*lt(hypot(X-800\\,Y-400)\\,380)'",
            "-frames:v",
            "1",
        ],
    )
}

#[test]
fn scaled_watermarks_keep_their_edges_clean() {
    // A white logo on a white canvas must not get a darker ring where its edge was
    // scaled down.
    let mut p = Project::default();
    p.settings.canvas = [320, 180];
    p.settings.background = [255, 255, 255, 255];
    p.settings.watermark = Some(Watermark {
        path: disc_logo(),
        anchor: Anchor::Center,
        size: 0.75,
        opacity: 1.0,
        margin: 0.0,
        enabled: true,
    });
    let mut cache = SceneCache::new();
    let scene = build_scene(&p, Time::ZERO, 1.0, &mut cache, |_| None);
    let [watermark] = &scene.layers[..] else {
        panic!("the watermark: {:#?}", scene.layers);
    };
    let picture = image(watermark);
    assert!(picture.width < 1600, "scaled: {} px", picture.width);
    // Premultiplied texels of white keep their color channels at their alpha.
    let darkest = picture
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| px[3] as i32 - px[0] as i32)
        .max()
        .unwrap();
    assert!(darkest <= 1, "an edge texel is {darkest} darker than white");

    let rgba = match render_frame(&p, Time::ZERO, [320, 180], None) {
        Ok(rgba) => rgba,
        Err(err) => {
            eprintln!("skipping: {err}");
            return;
        }
    };
    let darkest = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| px[0].min(px[1]))
        .min()
        .unwrap();
    assert!(darkest >= 250, "darkest pixel {darkest} (expected white)");
}

/// A 1600×800 white disc whose edge fades out over 4 px, on transparent black.
fn soft_disc() -> PathBuf {
    fixture(
        "soft-disc.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=black@0:s=1600x800,format=rgba,\
             geq=r='255*lt(hypot(X-800\\,Y-400)\\,384)':g='255*lt(hypot(X-800\\,Y-400)\\,384)':\
             b='255*lt(hypot(X-800\\,Y-400)\\,384)':\
             a='255*clip((384-hypot(X-800\\,Y-400))/4\\,0\\,1)'",
            "-frames:v",
            "1",
        ],
    )
}

#[test]
fn scaled_pictures_keep_their_edges_clean() {
    // A picture clip with soft edges, decoded and drawn much smaller than it is: on a
    // white canvas, a white picture must not get a darker ring around it.
    let path = soft_disc();
    let mut p = Project::default();
    p.settings.canvas = [320, 180];
    p.media.push(MediaItem {
        id: MediaId(1),
        name: "soft-disc.png".into(),
        info: ct_media::probe(&path).unwrap(),
        path,
        cursor: None,
        provenance: None,
    });
    let source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    let picture = Clip::new(
        Time::ZERO,
        Time::from_seconds(5.0),
        source,
        Time::ZERO,
        None,
    );
    p.timeline.insert_clip(0, picture).unwrap();
    // On black, the disc shows (the picture fills 320 × 160 in the middle).
    p.settings.background = [0, 0, 0, 255];
    let Some(on_black) = render(&p, [320, 180]) else {
        return;
    };
    assert_eq!(pixel(&on_black, 320, 160, 90), [255; 3]);
    assert_eq!(pixel(&on_black, 320, 20, 90), [0; 3]);
    p.settings.background = [255, 255, 255, 255];
    let rgba = render(&p, [320, 180]).unwrap();
    let darkest = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| px[0].min(px[1]).min(px[2]))
        .min()
        .unwrap();
    assert!(darkest >= 250, "darkest pixel {darkest} (expected white)");
}

#[test]
fn resizing_the_watermark_decodes_it_once() {
    // Dragging the size slider shows the picture at many sizes; the file is decoded
    // once, and a small logo is used at its own size throughout.
    let mut p = Project::default();
    p.settings.watermark = Some(Watermark {
        path: disc_logo(),
        enabled: true,
        ..Watermark::default()
    });
    let mut cache = SceneCache::new();
    let mut widths = Vec::new();
    for step in 0..=58 {
        p.settings.watermark.as_mut().unwrap().size = (2 + step) as f32 / 100.0;
        let scene = build_scene(&p, Time::ZERO, 0.5, &mut cache, |_| None);
        let picture = image(&scene.layers[0]);
        widths.push(picture.width);
        // At least as wide as shown (up to its own size), less than a step wider.
        let shown = (2 + step) as f32 / 100.0 * 1920.0 * 0.5;
        assert!(
            picture.width as f32 >= shown.min(1600.0) - 0.5
                && (picture.width as f32) < shown * 1.2 + 1.0,
            "{} px for {shown} shown",
            picture.width
        );
    }
    assert_eq!(cache.watermark.loads(), 1, "decoded once");
    widths.dedup();
    assert!(widths.len() > 10, "{widths:?}");

    let mut serials = Vec::new();
    p.settings.watermark.as_mut().unwrap().path = red_logo();
    for step in 0..=58 {
        p.settings.watermark.as_mut().unwrap().size = (2 + step) as f32 / 100.0;
        let scene = build_scene(&p, Time::ZERO, 2.0, &mut cache, |_| None);
        serials.push(image(&scene.layers[0]).serial);
    }
    assert_eq!(cache.watermark.loads(), 2);
    serials.dedup();
    assert_eq!(serials.len(), 1, "a 64 px logo is never scaled up");
}

#[test]
fn rendered_frames_show_device_background_and_watermark() {
    let mut p = Project::default();
    p.settings.canvas = [320, 180];
    p.settings.background = [0, 0, 0, 255];
    let bg = Background {
        colors: [[40, 60, 120, 255], [40, 60, 120, 255], [40, 60, 120, 255]],
        ..Background::new(BackgroundKind::Flow)
    };
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(5.0),
                ClipSource::Background(bg),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    // A white screen of 160 × 90 in the middle, in a dark phone.
    p.timeline.add_track(1);
    let mut white = color_clip(0.0, 5.0, [255, 255, 255, 255]);
    white.transform.scale.value = 0.5;
    white.effects.device_frame = Some(DeviceFrame {
        kind: DeviceKind::Phone,
        light: false,
    });
    p.timeline.insert_clip(1, white).unwrap();
    p.settings.watermark = Some(Watermark {
        path: red_logo(),
        anchor: Anchor::TopLeft,
        size: 0.25,
        opacity: 1.0,
        margin: 10.0,
        enabled: true,
    });
    let rgba = match render_frame(&p, Time::from_seconds(1.0), [640, 360], None) {
        Ok(rgba) => rgba,
        Err(err) => {
            eprintln!("skipping: {err}");
            return;
        }
    };
    let px = |x: usize, y: usize| {
        let i = (y * 640 + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    assert_eq!(px(320, 180), [255, 255, 255], "screen");
    // The phone's bezel just outside the screen (80..240 × 45..135 on the canvas).
    let bezel = px(320, 2 * 45 - 4);
    assert!(bezel.iter().all(|&v| v < 30), "dark bezel: {bezel:?}");
    let backdrop = px(620, 300);
    assert!(
        backdrop[0].abs_diff(40) <= 2 && backdrop[2].abs_diff(120) <= 2,
        "background: {backdrop:?}"
    );
    // The logo: 80 × 40 at (10, 10).
    let logo = px(2 * 50, 2 * 30);
    assert!(
        logo[0] >= 250 && logo[1] <= 2 && logo[2] <= 2,
        "watermark: {logo:?}"
    );
    assert!(px(2 * 95, 2 * 30)[0] < 60, "beside the watermark");
}

#[test]
fn exported_frames_carry_the_watermark() {
    let mut p = Project::default();
    p.settings.canvas = [320, 180];
    p.timeline
        .insert_clip(0, color_clip(0.0, 1.0, [0, 0, 255, 255]))
        .unwrap();
    p.settings.watermark = Some(Watermark {
        path: red_logo(),
        anchor: Anchor::BottomRight,
        size: 0.25,
        opacity: 0.8,
        margin: 10.0,
        enabled: true,
    });
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("scene-out")
        .join("watermark.mp4");
    let _ = std::fs::remove_file(&path);
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, Time::from_seconds(0.5)),
        size: [320, 180],
        frame_rate: FrameRate::FPS_30,
        kind: ExportKind::Video {
            passes: Default::default(),
            software_fallback: None,
            encoder: "libx264".into(),
            rate: RateControl::Quality(12),
            preset: Some("veryfast".into()),
            keyframe_interval: None,
            audio: None,
        },
        chapters: false,
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Mp4,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    if let Err(err) = export(&p, &job, None, &AtomicBool::new(false), |_| {}) {
        if matches!(err, ct_engine::export::ExportError::Gpu(_)) {
            eprintln!("skipping: {err}");
            return;
        }
        panic!("export failed: {err}");
    }
    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    for frame in [0, 10] {
        let f = decoder
            .frame_at(FrameRate::FPS_30.time_of_frame(frame))
            .unwrap()
            .unwrap();
        // 80 × 40 in the bottom right corner, 10 px in: 230..310 × 130..170.
        let [r, g, b, _] = f.pixel(270, 150);
        assert!(
            r.abs_diff(204) <= 16 && g <= 16 && b.abs_diff(51) <= 16,
            "frame {frame}: 80 % red over blue, got {r} {g} {b}"
        );
        let [r, _, b, _] = f.pixel(100, 60);
        assert!(
            r <= 16 && b >= 230,
            "frame {frame}: blue elsewhere, got {r} {b}"
        );
    }
}
