//! Shared generated fixture and flat reference columns, also used by app PNG tests.
use std::sync::Arc;

use ct_engine::audio_analysis::AudioAnalysis;
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::mixer::{OfflineMixer, TrackBusMixer};
use ct_engine::scene_cache::SceneCache;
use ct_model::annotation::AudioVisualizerSource as Binding;
use ct_model::{Annotation, Clip, ClipId, ClipSource, FrameRate, Group, Project, Speed, Time};
use ct_render::{Compositor, GpuContext, RenderTarget};

mod reduction;
// This standalone fixture is also included by independent app test modules.
#[allow(clippy::duplicate_mod)]
#[path = "../audio_spectrum_integration/fixture.rs"]
mod tones;
use reduction::{Signal, reduce};

const RATE: u32 = 48_000;
const BUCKET: usize = 480;
const COLUMN: [u32; 2] = [160, 360];

pub struct Case {
    pub project: Project,
    pub groups: [ClipId; 2],
    locals: [Project; 2],
    frozen: bool,
    _input: tones::ToneFixture,
}

impl Case {
    pub const SIZE: [u32; 2] = [480, 360];

    pub fn new(frozen: bool) -> Self {
        let input = tones::ToneFixture::new(3, false);
        let mut project = input.project();
        project.settings.canvas = Self::SIZE;
        project.settings.background = [0, 0, 0, 255];
        project.settings.frame_rate = FrameRate::FPS_59_94;
        project.settings.sample_rate = 44_100;
        project.timeline.tracks[0].volume = 0.125;
        visuals(&mut project, Binding::Composition, -160.0);
        let locals: [Project; 2] = std::array::from_fn(|index| {
            let mut local = input.project();
            local.settings.canvas = COLUMN;
            local.settings.background = [0, 0, 0, 0];
            local.timeline.tracks[0].volume = if index == 0 { 0.5 } else { 0.25 };
            let track = local.timeline.tracks[0].id;
            visuals(&mut local, Binding::TrackPreMaster(track), 0.0);
            local
        });
        assert_eq!(
            locals[0].timeline.tracks[0].id,
            locals[1].timeline.tracks[0].id
        );
        for row in 1..=3 {
            assert_eq!(
                locals[0].timeline.tracks[row].clips[0].id,
                locals[1].timeline.tracks[row].clips[0].id
            );
        }
        let groups = std::array::from_fn(|index| {
            let mut wrapper = Clip::new(
                Time::from_millis(200),
                Time::from_millis(2_700),
                ClipSource::Group(Box::new(Group {
                    timeline: locals[index].timeline.clone(),
                    canvas: Some(COLUMN),
                })),
                Time::from_millis(if index == 0 {
                    if frozen { 950 } else { 400 }
                } else {
                    300
                }),
                Some(Time::from_seconds(3.0)),
            );
            wrapper.speed = if index == 0 && frozen {
                Speed::STILL
            } else {
                Speed::from_factor(if index == 0 { 0.5 } else { 1.0 })
            };
            wrapper.transform.position.value = [index as f32 * 160.0, 0.0];
            wrapper.audio.volume.value = if index == 0 { 0.25 } else { 1.5 };
            let row = project.timeline.tracks.len();
            project.timeline.add_track(row);
            project.timeline.insert_clip(row, wrapper).unwrap()
        });
        project.timeline.validate().unwrap();
        project.validate_media_references().unwrap();
        Self {
            project,
            groups,
            locals,
            frozen,
            _input: input,
        }
    }

    /// Literal independent fixture clocks; never calls SourceMap or ScopeManifest.
    pub fn local_time(&self, index: usize, outer: Time) -> Time {
        if index == 0 {
            if self.frozen {
                Time::from_millis(950)
            } else {
                Time::from_millis(400) + (outer - Time::from_millis(200)) / 2
            }
        } else {
            Time::from_millis(300) + outer - Time::from_millis(200)
        }
    }

    pub fn references(&self, outer: Time) -> [Signal; 3] {
        let root_frames = buckets(outer) * BUCKET;
        let mut root = OfflineMixer::new(Arc::new(self.project.clone()), RATE)
            .with_analysis(AudioAnalysis::new());
        let mut pcm = vec![0.0; root_frames * 2];
        for start in (0..root_frames).step_by(137) {
            let end = (start + 137).min(root_frames);
            root.render(
                Time::from_samples(start as i64, RATE),
                &mut pcm[start * 2..end * 2],
            );
        }
        let composition = reduce(&pcm);
        let locals: [Signal; 2] = std::array::from_fn(|index| {
            let frames = buckets(self.local_time(index, outer)) * BUCKET;
            let local = Arc::new(self.locals[index].clone());
            let mut bus =
                TrackBusMixer::new(local.clone(), RATE, local.timeline.tracks[0].id).unwrap();
            let mut pcm = vec![f32::NAN; frames * 2];
            for start in (0..frames).step_by(137) {
                let end = (start + 137).min(frames);
                bus.render_interruptible(start as u64, &mut pcm[start * 2..end * 2], || false)
                    .unwrap();
            }
            assert_eq!(bus.position(), frames as u64);
            reduce(&pcm)
        });
        let [first, second] = locals;
        [composition, first, second]
    }

    pub fn finish(self) {
        let path = self.project.media[0].path.clone();
        let directory = path.parent().unwrap().to_path_buf();
        drop(self);
        assert!(
            !path.exists(),
            "generated readers must close before cleanup"
        );
        assert!(
            !directory.exists(),
            "owned generated directory must be removed"
        );
    }
}

fn buckets(at: Time) -> usize {
    at.to_samples(RATE).max(0) as usize / BUCKET
}

fn visuals(project: &mut Project, binding: Binding, x: f32) {
    for (index, mut annotation) in [
        Annotation::audio_level_bars(),
        Annotation::audio_waveform(),
        Annotation::audio_spectrum(),
    ]
    .into_iter()
    .enumerate()
    {
        annotation.audio_source = binding;
        annotation.size = [144.0, 92.0];
        annotation.style.fill = Some(match index {
            0 => [235, 60, 120, 255],
            1 => [60, 230, 170, 255],
            _ => [90, 120, 245, 255],
        });
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(3.0),
            ClipSource::Annotation(Box::new(annotation)),
            // Annotation source time must not become its local bus clock.
            Time::from_seconds(7.0),
            None,
        );
        clip.transform.position.value = [x, (index as f32 - 1.0) * 120.0];
        let row = index + 1;
        while project.timeline.tracks.len() <= row {
            project.timeline.add_track(project.timeline.tracks.len());
        }
        project.timeline.insert_clip(row, clip).unwrap();
    }
}

/// Three flat unbound-to-scope scenes, using only independent PCM reductions.
/// Concatenating columns cannot hide an alias in the production recursive resolver.
pub fn expected(case: &Case, outer: Time, gpu: &GpuContext) -> Vec<u8> {
    let signals = case.references(outer);
    let mut pixels = vec![0; (Case::SIZE[0] * Case::SIZE[1] * 4) as usize];
    for (column, signal) in signals.iter().enumerate() {
        let mut flat = Project::default();
        flat.settings.canvas = COLUMN;
        flat.settings.background = [0, 0, 0, 255];
        visuals(&mut flat, Binding::Composition, 0.0);
        let mut cache = SceneCache::new();
        let scene = build_scene_with_options(
            &flat,
            Time::from_seconds(1.0),
            1.0,
            &mut cache,
            |_| None,
            SceneOptions {
                audio_levels: Some(signal.peak),
                audio_waveform: Some(&signal.window),
                audio_spectrum: signal.spectrum.as_ref(),
                ..Default::default()
            },
        );
        let target = RenderTarget::new(&gpu.device, COLUMN);
        let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
        compositor.render(&scene, &target);
        let rgba = target.read_rgba(&gpu.device, &gpu.queue);
        for row in 0..COLUMN[1] as usize {
            let from = row * COLUMN[0] as usize * 4;
            let to = (row * Case::SIZE[0] as usize + column * COLUMN[0] as usize) * 4;
            pixels[to..to + COLUMN[0] as usize * 4]
                .copy_from_slice(&rgba[from..from + COLUMN[0] as usize * 4]);
        }
    }
    pixels
}

pub fn column(pixels: &[u8], index: usize) -> Vec<u8> {
    (0..COLUMN[1] as usize)
        .flat_map(|row| {
            let start = (row * Case::SIZE[0] as usize + index * COLUMN[0] as usize) * 4;
            pixels[start..start + COLUMN[0] as usize * 4]
                .iter()
                .copied()
        })
        .collect()
}

pub fn assert_cells(pixels: &[u8]) {
    for row in 0..3 {
        for column in 0..3 {
            let colored = (row * 120..(row + 1) * 120)
                .flat_map(|y| (column * 160..(column + 1) * 160).map(move |x| (y * 480 + x) * 4))
                .filter(|&i| pixels[i..i + 3].iter().any(|&v| v > 40))
                .count();
            assert!(
                colored > 16,
                "visualizer row {row}, source column {column} is empty"
            );
        }
    }
}

pub fn same(actual: &[u8], expected: &[u8], context: &str) {
    assert_eq!(actual.len(), expected.len(), "{context}: size");
    let mismatch = actual.iter().zip(expected).position(|(a, b)| a != b);
    assert!(
        mismatch.is_none(),
        "{context}: first differing byte {mismatch:?}"
    );
}
