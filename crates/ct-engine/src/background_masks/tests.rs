//! Masks follow their source picture by picture in scenes, frame renders and exports,
//! also inside groups; a missing or unreadable mask is recorded, never drawn around.

use super::*;
use crate::composition::{SceneOptions, build_scene_with_options};
use crate::export::{
    ExportError, ExportFrames, ExportJob, ExportKind, OutputFit, PassMode, export,
    export_with_background_masks, render_frame_with_fit_interruptible, render_frame_with_masks,
};
use crate::scene_cache::SceneCache;
use ct_media::proxy::{Limits, Profile, generate_derived};
use ct_media::{Container, MediaWriter, MuxOptions, RateControl, VideoDecoder, VideoSettings};
use ct_model::effects::BackgroundRemoval;
use ct_model::{FrameRate, Group, MediaId, MediaItem};
use ct_render::{LayerContent, Scene};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const FRAMES: u8 = 12;
const SIZE: [u32; 2] = [64, 32];
const BLUE: [u8; 3] = [0, 0, 255];

/// Source frame `i` is a uniform grey of this shade.
fn shade(i: u8) -> u8 {
    20 + i * 15
}

/// The mask computed from a source picture: its inverted grey.
fn coverage(shade: u8) -> u8 {
    255 - shade
}

struct Fixture {
    dir: PathBuf,
    source: PathBuf,
    mask: PathBuf,
    index: Arc<ProxyIndex>,
    /// Timestamps of the source pictures.
    pts: Vec<Time>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ct-background-masks-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        let source = dir.join("source.mkv");
        // An NTSC rate: source timestamps are not on the mask storage grid.
        let mut writer = MediaWriter::create(
            &source,
            Some(&VideoSettings {
                encoder: "ffv1".into(),
                width: SIZE[0],
                height: SIZE[1],
                frame_rate: FrameRate::new(30_000, 1_001),
                rate: RateControl::Quality(0),
                keyframe_interval: Some(1),
                preset: None,
            }),
            None,
            &[],
        )
        .unwrap();
        for i in 0..FRAMES {
            let v = shade(i);
            writer
                .write_video(
                    &[v, v, v, 255].repeat((SIZE[0] * SIZE[1]) as usize),
                    SIZE[0],
                    SIZE[1],
                )
                .unwrap();
        }
        writer.finish().unwrap();
        let mask = dir.join("mask.mkv");
        let index = generate_derived(
            &source,
            0,
            &mask,
            Profile::default(),
            Limits {
                max_output_bytes: 64 << 20,
                max_frames: 1_000,
            },
            &|| false,
            |_| {},
            |frame| {
                for pixel in frame.rgba.as_chunks_mut::<4>().0 {
                    let v = coverage(pixel[0]);
                    *pixel = [v, v, v, 255];
                }
                Ok(())
            },
        )
        .unwrap();
        let pts = index.timestamps().to_vec();
        assert_eq!(pts.len(), usize::from(FRAMES));
        Self {
            dir,
            source,
            mask,
            index: Arc::new(index),
            pts,
        }
    }

    fn binding(&self, mask: &Path) -> MaskBinding {
        MaskBinding::new(
            self.source.clone(),
            0,
            mask.to_path_buf(),
            Arc::clone(&self.index),
            Time::ZERO..Time::from_seconds(60.0),
            Arc::new(()),
        )
        .unwrap()
    }

    fn masks(&self) -> BackgroundMasks {
        BackgroundMasks::new([self.binding(&self.mask)]).unwrap()
    }

    fn item(&self) -> MediaItem {
        MediaItem {
            id: MediaId(1),
            name: "source.mkv".into(),
            path: self.source.clone(),
            info: ct_media::probe(&self.source).unwrap(),
            cursor: None,
            provenance: None,
        }
    }

    fn clip(&self, removal: Option<BackgroundRemoval>) -> Clip {
        let item = self.item();
        let mut clip = Clip::new(
            Time::ZERO,
            item.info.duration,
            ClipSource::Media {
                media: item.id,
                video_stream: Some(0),
                audio_stream: None,
            },
            Time::ZERO,
            Some(item.info.duration),
        );
        clip.effects.background_removal = removal;
        clip
    }

    /// The source clip filling the canvas, removing its background.
    fn project(&self) -> Project {
        let mut project = Project::default();
        project.settings.canvas = SIZE;
        project.settings.frame_rate = FrameRate::new(30_000, 1_001);
        project.settings.background = [BLUE[0], BLUE[1], BLUE[2], 255];
        project.media.push(self.item());
        project
            .timeline
            .insert_clip(0, self.clip(Some(BackgroundRemoval::default())))
            .unwrap();
        project
    }

    /// The same clip inside a group.
    fn grouped_project(&self) -> Project {
        let mut project = self.project();
        let inner = project.timeline.clone();
        let duration = self.item().info.duration;
        project.timeline = Project::default().timeline;
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    duration,
                    ClipSource::Group(Box::new(Group::new(inner))),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        project
    }

    /// Times inside every source picture: its start, just after it and its last tick.
    fn times(&self) -> Vec<(u8, Time)> {
        let mut times = Vec::new();
        for (i, start) in self.pts.iter().enumerate() {
            let end = self
                .pts
                .get(i + 1)
                .copied()
                .unwrap_or(*start + Time::from_millis(30));
            for t in [*start, *start + Time::from_millis(1), end - Time(1)] {
                times.push((i as u8, t));
            }
        }
        // Out of order, as when scrubbing.
        times.reverse();
        times.rotate_left(5);
        times
    }
}

fn scene(project: &Project, masks: &BackgroundMasks, frames: &mut ExportFrames, t: Time) -> Scene {
    let mut cache = SceneCache::new();
    build_scene_with_options(
        project,
        t,
        1.0,
        &mut cache,
        |id| frames.frame(project, id, t),
        SceneOptions {
            background_masks: Some(masks),
            ..Default::default()
        },
    )
}

fn coverage_of_frame(i: u8) -> u8 {
    coverage(shade(i))
}

/// The frame whose value (by `of`) is nearest to `value`.
fn nearest(value: u8, of: fn(u8) -> u8) -> u8 {
    (0..FRAMES)
        .min_by_key(|&i| (i32::from(of(i)) - i32::from(value)).abs())
        .unwrap()
}

/// The first value of the picture and of the mask of the scene's masked layer.
fn picture_and_mask(scene: &Scene) -> Option<(u8, u8)> {
    scene.layers.iter().find_map(|layer| {
        let mask = layer.style.as_ref()?.alpha_mask.as_ref()?;
        let LayerContent::PremultipliedImage(image) = &layer.content else {
            return None;
        };
        Some((image.rgba[0], mask.mask.coverage[0]))
    })
}

#[test]
fn each_picture_gets_the_mask_computed_from_it() {
    let fixture = Fixture::new();
    let project = fixture.project();
    let masks = fixture.masks();
    let mut frames = ExportFrames::new((SIZE[0] * 2, SIZE[1] * 2));
    for (i, t) in fixture.times() {
        let scene = scene(&project, &masks, &mut frames, t);
        let (picture, mask) = picture_and_mask(&scene).expect("masked picture layer");
        // Colour conversion may round the stored greys by a step, so pictures are
        // told apart by their nearest shade. Within the decoders' timestamp tolerance
        // before the next picture, the next one may already show; the mask must
        // always be the one computed from the shown picture.
        let shown = nearest(picture, shade);
        assert!(
            shown == i || shown == i + 1,
            "picture {picture} (frame {shown}) at {t:?}, frame {i}"
        );
        assert_eq!(
            nearest(mask, coverage_of_frame),
            shown,
            "mask {mask} at {t:?}"
        );
        assert_eq!(masks.take_unavailable(), None);
        masks.finish_frame();
    }
}

#[test]
fn edge_settings_become_the_layers_ramp() {
    let fixture = Fixture::new();
    let mut project = fixture.project();
    let removal = BackgroundRemoval {
        edge: 0.5,
        softness: 0.5,
    };
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.effects.background_removal = Some(removal);
    let masks = fixture.masks();
    let mut frames = ExportFrames::new((SIZE[0] * 2, SIZE[1] * 2));
    let scene = scene(&project, &masks, &mut frames, fixture.pts[3]);
    let style = scene
        .layers
        .iter()
        .find_map(|layer| layer.style.as_ref()?.alpha_mask.clone())
        .unwrap();
    assert_eq!((style.low, style.high), removal.ramp());
}

#[test]
fn clips_without_the_effect_or_without_masks_draw_unmasked() {
    let fixture = Fixture::new();
    let mut frames = ExportFrames::new((SIZE[0] * 2, SIZE[1] * 2));
    let t = fixture.pts[2];

    // No effect: nothing is looked up or recorded.
    let mut plain = fixture.project();
    plain.timeline.tracks[0].clips[0].effects.background_removal = None;
    let masks = fixture.masks();
    assert_eq!(
        picture_and_mask(&scene(&plain, &masks, &mut frames, t)),
        None
    );
    assert_eq!(masks.take_unavailable(), None);

    // The effect without a mask for its source: drawn unmasked, recorded once.
    let project = fixture.project();
    let none = BackgroundMasks::none();
    assert_eq!(
        picture_and_mask(&scene(&project, &none, &mut frames, t)),
        None
    );
    let unavailable = none.take_unavailable().expect("recorded");
    assert_eq!(unavailable.source, fixture.source);
    assert_eq!(unavailable.reason, MaskUnavailableReason::Missing);
    assert_eq!(none.take_unavailable(), None, "taken");

    // A mask of another stream of the same file does not stand in.
    let other = MaskBinding::new(
        fixture.source.clone(),
        1,
        fixture.mask.clone(),
        Arc::clone(&fixture.index),
        Time::ZERO..Time::from_seconds(60.0),
        Arc::new(()),
    );
    assert_eq!(other.unwrap_err(), MaskBindingError::MismatchedStream);
}

#[test]
fn duplicate_bindings_are_refused() {
    let fixture = Fixture::new();
    let result = BackgroundMasks::new([
        fixture.binding(&fixture.mask),
        fixture.binding(&fixture.mask),
    ]);
    assert_eq!(result.unwrap_err(), MaskBindingError::Duplicate);
}

#[test]
fn unreadable_masks_are_recorded_every_frame_without_reopening() {
    let fixture = Fixture::new();
    let project = fixture.project();
    let masks = BackgroundMasks::new([fixture.binding(&fixture.dir.join("gone.mkv"))]).unwrap();
    let mut frames = ExportFrames::new((SIZE[0] * 2, SIZE[1] * 2));
    for &t in &fixture.pts[..3] {
        assert_eq!(
            picture_and_mask(&scene(&project, &masks, &mut frames, t)),
            None
        );
        let unavailable = masks.take_unavailable().expect("recorded each frame");
        assert!(
            matches!(unavailable.reason, MaskUnavailableReason::Unreadable(_)),
            "{unavailable:?}"
        );
        masks.finish_frame();
    }
    assert!(masks.lock().decoders.is_empty());
}

#[test]
fn finished_frames_close_decoders_of_clips_no_longer_drawn() {
    let fixture = Fixture::new();
    let project = fixture.project();
    let masks = fixture.masks();
    let mut frames = ExportFrames::new((SIZE[0] * 2, SIZE[1] * 2));
    scene(&project, &masks, &mut frames, fixture.pts[0]);
    masks.finish_frame();
    assert_eq!(masks.lock().decoders.len(), 1);
    // A frame that does not draw the clip.
    masks.finish_frame();
    assert!(masks.lock().decoders.is_empty());
}

fn gpu() -> Option<ct_render::GpuContext> {
    match ct_render::headless_device() {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            eprintln!("skipping GPU test: {error}");
            None
        }
    }
}

/// The clip's grey over blue at the coverage of its mask.
fn expected(shade: u8) -> [u8; 3] {
    let a = f32::from(coverage(shade)) / 255.0;
    BLUE.map(|b| (f32::from(b) * (1.0 - a) + f32::from(shade) * a).round() as u8)
}

#[track_caller]
fn assert_rgb(got: &[u8], expected: [u8; 3], tolerance: i32, what: &str) {
    for c in 0..3 {
        assert!(
            (i32::from(got[c]) - i32::from(expected[c])).abs() <= tolerance,
            "{what}: {:?}, expected {expected:?}",
            &got[..3]
        );
    }
}

#[test]
fn rendered_frames_use_the_masks_also_inside_groups() {
    let Some(gpu) = gpu() else { return };
    let fixture = Fixture::new();
    let cancel = AtomicBool::new(false);
    for project in [fixture.project(), fixture.grouped_project()] {
        let masks = fixture.masks();
        for i in [0, 5, 11] {
            let rgba = render_frame_with_masks(
                &project,
                fixture.pts[usize::from(i)],
                SIZE,
                OutputFit::Contain,
                Some(&gpu),
                &cancel,
                &masks,
            )
            .unwrap();
            let center = ((SIZE[1] / 2 * SIZE[0] + SIZE[0] / 2) * 4) as usize;
            assert_rgb(
                &rgba[center..],
                expected(shade(i)),
                3,
                &format!("frame {i}"),
            );
        }
    }
    // Without masks the frame is refused instead of showing the background.
    let refused = render_frame_with_fit_interruptible(
        &fixture.grouped_project(),
        fixture.pts[0],
        SIZE,
        OutputFit::Contain,
        Some(&gpu),
        &cancel,
    );
    assert!(
        matches!(refused, Err(ExportError::BackgroundMaskUnavailable { .. })),
        "{refused:?}"
    );
}

fn job(path: PathBuf, frames: u8) -> ExportJob {
    let rate = FrameRate::new(30_000, 1_001);
    ExportJob {
        path,
        range: (Time::ZERO, rate.time_of_frame(i64::from(frames))),
        size: SIZE,
        frame_rate: rate,
        mux: MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        },
        fit: OutputFit::Contain,
        captions: Default::default(),
        chapters: false,
        kind: ExportKind::Video {
            encoder: "ffv1".into(),
            rate: RateControl::Quality(0),
            preset: None,
            keyframe_interval: Some(1),
            audio: None,
            passes: PassMode::Single,
            software_fallback: None,
        },
        mark_synthetic: false,
    }
}

#[test]
fn exports_mask_every_frame_and_refuse_without_masks() {
    let Some(gpu) = gpu() else { return };
    let fixture = Fixture::new();
    let project = fixture.project();
    let cancel = AtomicBool::new(false);

    let refused = fixture.dir.join("refused.mkv");
    let result = export(
        &project,
        &job(refused.clone(), 4),
        Some(&gpu),
        &cancel,
        |_| {},
    );
    assert!(
        matches!(result, Err(ExportError::BackgroundMaskUnavailable { .. })),
        "{result:?}"
    );
    assert!(!refused.exists(), "no output without masks");

    let path = fixture.dir.join("masked.mkv");
    export_with_background_masks(
        &project,
        &job(path.clone(), FRAMES),
        Some(&gpu),
        &cancel,
        None,
        &fixture.masks(),
        |_| {},
    )
    .unwrap();
    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    for i in 0..FRAMES {
        let frame = decoder.next_frame().unwrap().expect("exported frame");
        let center = ((frame.height / 2 * frame.width + frame.width / 2) * 4) as usize;
        assert_rgb(
            &frame.rgba[center..],
            expected(shade(i)),
            4,
            &format!("frame {i}"),
        );
    }
}

fn spanned(fixture: &Fixture, span: std::ops::Range<Time>) -> MaskBinding {
    MaskBinding::new(
        fixture.source.clone(),
        0,
        fixture.mask.clone(),
        Arc::clone(&fixture.index),
        span,
        Arc::new(()),
    )
    .unwrap()
}

#[test]
fn masks_serve_only_the_source_times_of_their_span() {
    let fixture = Fixture::new();
    let project = fixture.project();
    let pts = &fixture.pts;
    // A mask of pictures 3..6 and a later one of pictures 8..: picture 7 has none.
    let masks = BackgroundMasks::new([
        spanned(&fixture, pts[3]..pts[6]),
        spanned(&fixture, pts[8]..Time::from_seconds(60.0)),
    ])
    .unwrap();
    let mut frames = ExportFrames::new((SIZE[0] * 2, SIZE[1] * 2));
    for (i, masked) in [
        (2, false),
        (3, true),
        (5, true),
        (7, false),
        (8, true),
        (11, true),
    ] {
        let scene = scene(&project, &masks, &mut frames, pts[i]);
        let found = picture_and_mask(&scene);
        let unavailable = masks.take_unavailable();
        assert_eq!(found.is_some(), masked, "picture {i}");
        assert_eq!(unavailable.is_some(), !masked, "picture {i}");
        if let Some((picture, mask)) = found {
            assert_eq!(nearest(mask, coverage_of_frame), nearest(picture, shade));
        }
        masks.finish_frame();
    }
    assert_eq!(
        MaskBinding::new(
            fixture.source.clone(),
            0,
            fixture.mask.clone(),
            Arc::clone(&fixture.index),
            pts[3]..pts[3],
            Arc::new(()),
        )
        .unwrap_err(),
        MaskBindingError::EmptySpan
    );
}

#[test]
fn source_spans_cover_speed_and_transition_handles() {
    use ct_model::transition::{Transition, TransitionKind};
    let fixture = Fixture::new();
    let mut project = fixture.project();
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.start = Time::from_millis(1_000);
    clip.source_in = Time::from_millis(100);
    clip.duration = Time::from_millis(100);
    assert_eq!(
        source_span(&project, &project.timeline.tracks[0].clips[0]),
        Some(Time::from_millis(100)..Time::from_millis(200))
    );
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.transitions.start = Some(Transition {
        kind: TransitionKind::Fade,
        duration: Time::from_millis(50),
        easing: None,
    });
    let span = source_span(&project, &project.timeline.tracks[0].clips[0]).unwrap();
    assert_eq!(span, Time::from_millis(50)..Time::from_millis(200));
    // Still images and other sources need no mask.
    let mut still = project.timeline.tracks[0].clips[0].clone();
    still.source = ClipSource::Color([0, 0, 0, 255]);
    assert_eq!(source_span(&project, &still), None);
}
