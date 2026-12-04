//! Renders the timeline to a file: frame-exact decoding, GPU compositing, encoding.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ct_media::{
    AudioSettings, Chapter, FrameAt, GifWriter, MediaError, MediaWriter, RateControl, VideoDecoder,
    VideoSettings,
};
use ct_model::{ClipId, ClipSource, FrameRate, MediaKind, Project, Time};
use ct_render::{Compositor, GpuContext, ImageData, RenderTarget, headless_device};

use crate::composition::{SceneOptions, build_scene_with_options, source_time};
use crate::freeze_region::{StillPatch, Stills};
use crate::mixer::OfflineMixer;
use crate::scene_cache::SceneCache;

mod audio_sources;
pub use audio_sources::validate_visual_audio_sources;
mod chapters;
pub use chapters::collect_chapters;
mod levels;
pub mod marking;
pub use marking::Marking;
mod options;
pub use options::{OutputFit, PassMode, VideoEncoding};
mod fit;
pub use fit::{constrain_rasters, fit_scene, rasters_fit};
mod runner;
pub use runner::{export, export_with_background_masks, export_with_chapters};

/// Audio is rendered in blocks of this many frames for audio-only exports.
const AUDIO_BLOCK: usize = 4096;

#[derive(Debug, Clone, PartialEq)]
pub enum ExportKind {
    Video {
        encoder: String,
        rate: RateControl,
        preset: Option<String>,
        keyframe_interval: Option<u32>,
        audio: Option<AudioSettings>,
        passes: PassMode,
        software_fallback: Option<VideoEncoding>,
    },
    Gif,
    Audio(AudioSettings),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportJob {
    pub captions: crate::captions::CaptionExport,
    pub mux: ct_media::MuxOptions,
    pub fit: OutputFit,
    pub path: PathBuf,
    /// Timeline range to export (start inclusive, end exclusive).
    pub range: (Time, Time),
    /// Output picture size (the canvas is scaled to it).
    pub size: [u32; 2],
    pub frame_rate: FrameRate,
    pub kind: ExportKind,
    /// Write timeline markers as chapters (MP4, MKV, MOV).
    pub chapters: bool,
    /// Say in the file's metadata that it contains synthetic media when it does
    /// ([`marking`]). On unless the person switched it off for this export, which
    /// removes the metadata and nothing else. A container keeps of it what its
    /// muxer writes (`ct_media::Container::metadata`).
    pub mark_synthetic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub elapsed: Duration,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            self.done as f32 / self.total as f32
        }
    }

    /// Estimated remaining time based on the average speed so far.
    pub fn remaining(&self) -> Option<Duration> {
        (self.done > 0).then(|| {
            self.elapsed
                .mul_f64((self.total - self.done.min(self.total)) as f64 / self.done as f64)
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error("GPU: {0}")]
    Gpu(String),
    #[error(transparent)]
    AudioLevels(crate::audio_levels::LevelError),
    #[error(transparent)]
    AudioScope(#[from] crate::audio_levels::scopes::ScopeError),
    #[error("audio visualizer source is unavailable for visual export")]
    AudioSourceUnavailable,
    #[error(transparent)]
    LottieSample(#[from] crate::scene_cache::LottieSampleError),
    #[error(transparent)]
    MotionBlurSample(#[from] crate::scene_cache::MotionBlurSampleError),
    /// A clip's source file exists but its picture cannot be decoded, so the output
    /// would silently lack that clip.
    #[error("the source {} cannot be decoded: {error}", path.display())]
    SourceUnreadable { path: PathBuf, error: String },
    /// A visible clip removes its background but its mask is missing or unreadable,
    /// so the output would show the clip with its background.
    #[error(
        "the background removal mask of {} is not available",
        unavailable.source.display()
    )]
    BackgroundMaskUnavailable {
        unavailable: crate::background_masks::MaskUnavailable,
    },
    #[error("the export was cancelled")]
    Cancelled,
    #[error("nothing to export in the selected range")]
    Empty,
}

impl From<crate::scene_cache::SceneSampleError> for ExportError {
    fn from(error: crate::scene_cache::SceneSampleError) -> Self {
        match error {
            crate::scene_cache::SceneSampleError::Lottie(error) => Self::LottieSample(error),
            crate::scene_cache::SceneSampleError::MotionBlur(error) => {
                Self::MotionBlurSample(error)
            }
        }
    }
}

/// Number of output frames for `job`.
pub fn frame_count(job: &ExportJob) -> u64 {
    let duration = job.range.1 - job.range.0;
    let frames = job.frame_rate.frame_at(duration);
    // Include a final partial frame.
    if job.frame_rate.time_of_frame(frames) < duration {
        frames as u64 + 1
    } else {
        frames as u64
    }
}

/// Number of scheduled visual frames when the range and frame clock are representable.
/// Set `needs_final_edge` for a sink that evaluates the end of the last frame.
pub fn checked_video_frame_count(
    range: (Time, Time),
    rate: FrameRate,
    needs_final_edge: bool,
) -> Result<u64, ExportError> {
    let ticks = i128::from(checked_duration(range)?.ticks());
    let numerator = i128::from(rate.num);
    let period = i128::from(rate.den) * i128::from(ct_model::time::TICKS_PER_SECOND);
    // A sub-tick frame period eventually assigns the same timeline tick to
    // consecutive frames. Such a schedule cannot preserve distinct times.
    if numerator == 0 || period == 0 || numerator > period {
        return Err(invalid_frame_clock());
    }

    let floor = ticks * numerator / period;
    // Match FrameRate's nearest-tick conversion and frame_count's partial-frame rule.
    let rounded_tick = |index| (index * period + numerator / 2) / numerator;
    let planned = floor + i128::from(rounded_tick(floor) < ticks);
    // Both visual sinks increment a signed frame index after each submission.
    let count = i64::try_from(planned).map_err(|_| invalid_frame_clock())?;
    let last = i64::try_from(rounded_tick(planned - 1)).map_err(|_| invalid_frame_clock())?;
    range
        .0
        .ticks()
        .checked_add(last)
        .ok_or_else(invalid_frame_clock)?;
    if needs_final_edge {
        i64::try_from(rounded_tick(planned)).map_err(|_| invalid_frame_clock())?;
    }
    Ok(count as u64)
}

fn checked_duration(range: (Time, Time)) -> Result<Time, ExportError> {
    if range.1 <= range.0 {
        return Err(ExportError::Empty);
    }
    range
        .1
        .ticks()
        .checked_sub(range.0.ticks())
        .map(Time)
        .ok_or_else(|| {
            MediaError::Unsupported("export range duration is unrepresentable".into()).into()
        })
}

fn invalid_frame_clock() -> ExportError {
    MediaError::Unsupported("export frame clock is unrepresentable".into()).into()
}

/// Runs an export. `progress` is called after every frame (or audio block).
/// On error or cancellation the partial output file is removed.
#[derive(Clone, Copy)]
struct WriterContext<'a> {
    pass: &'a ct_media::EncoderPass,
    chapters: &'a [Chapter],
    movie_timescale: Option<u32>,
    /// The metadata of the file: the marking of synthetic media, or nothing.
    metadata: &'a [(String, String)],
    /// Masks of clips that remove their background; None has no masks.
    background_masks: Option<&'a crate::background_masks::BackgroundMasks>,
}

fn export_inner(
    project: &Project,
    job: &ExportJob,
    gpu: Option<&GpuContext>,
    cancel: &AtomicBool,
    writer: WriterContext<'_>,
    frames: u64,
    progress: impl FnMut(Progress),
) -> Result<(), ExportError> {
    let container = job.mux.container;
    let soft = matches!(
        job.captions,
        crate::captions::CaptionExport::Soft | crate::captions::CaptionExport::Ass
    );
    if soft
        && (!matches!(job.kind, ExportKind::Video { .. })
            || !matches!(
                container,
                ct_media::Container::Mp4 | ct_media::Container::Mov | ct_media::Container::Matroska
            )
            || (job.captions == crate::captions::CaptionExport::Ass
                && container != ct_media::Container::Matroska))
    {
        return Err(MediaError::Unsupported(
            "soft captions require MP4/MOV (mov_text) or MKV (SRT/ASS); ASS requires MKV".into(),
        )
        .into());
    }
    if job.range.1 <= job.range.0 {
        return Err(ExportError::Empty);
    }
    if let Some(dir) = job.path.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir).map_err(MediaError::from)?;
    }
    let result = match &job.kind {
        ExportKind::Audio(settings) => {
            export_audio(project, job, settings, cancel, writer, progress)
        }
        _ => export_video(project, job, gpu, cancel, writer, frames, progress),
    };
    if result.is_err() {
        let _ = std::fs::remove_file(&job.path);
    }
    result
}

fn chapters(project: &Project, job: &ExportJob) -> Vec<Chapter> {
    if !job.chapters {
        return Vec::new();
    }
    chapters::collect(project, job.range)
}

/// Pictures of media clips for rendering the timeline frame by frame (export and
/// "export frame"): one decoder per clip, frame-exact at any speed. A media frame is
/// converted once however many output frames show it (slow motion, stills) and keeps
/// its serial, so the compositor uploads it once. Freeze regions are pasted in.
pub struct ExportFrames {
    clips: HashMap<ClipId, ClipFrames>,
    /// Decoded pictures are scaled down to fit.
    max_size: (u32, u32),
    camera_sizes: HashMap<ClipId, (u32, u32)>,
    /// Conversions of the decoders already freed.
    retired: u64,
    /// The first source that exists but could not be opened for decoding.
    unreadable: Option<(PathBuf, String)>,
}

struct ClipFrames {
    decoder: VideoDecoder,
    max_size: Option<(u32, u32)>,
    /// The picture handed out last.
    last: Option<Shown>,
    stills: Stills,
}

struct Shown {
    /// Timestamp of its media frame.
    pts: Time,
    /// The freeze region pasted into it.
    patch: Option<StillPatch>,
    image: ImageData,
}

impl ClipFrames {
    fn conversions(&self) -> u64 {
        self.decoder.conversions() + self.stills.conversions()
    }
}

impl ExportFrames {
    pub fn new(max_size: (u32, u32)) -> Self {
        Self {
            clips: HashMap::new(),
            max_size,
            camera_sizes: HashMap::new(),
            retired: 0,
            unreadable: None,
        }
    }

    /// The error for a clip source that exists but could not be opened since the
    /// last call. A missing file is not one: opening the project already reports
    /// missing media, and the export leaves those clips out as before.
    pub fn take_failure(&mut self) -> Option<ExportError> {
        self.unreadable
            .take()
            .map(|(path, error)| ExportError::SourceUnreadable { path, error })
    }

    /// Prepare bounded source detail for this output frame before building its scene.
    pub fn prepare_camera(&mut self, project: &Project, t: Time, scale: [f32; 2], gpu_limit: u32) {
        self.camera_sizes =
            crate::media_demand::for_project(project, t, scale, self.max_size, gpu_limit);
    }

    /// The picture of media clip `clip_id` at timeline time `t` (premultiplied).
    pub fn frame(&mut self, project: &Project, clip_id: ClipId, t: Time) -> Option<ImageData> {
        let request = crate::nested::frames(project, t)
            .into_iter()
            .find(|request| request.id == clip_id);
        let clip = request
            .as_ref()
            .map(|request| request.clip)
            .or_else(|| project.timeline.clip(clip_id))?;
        let ClipSource::Media {
            media,
            video_stream,
            ..
        } = &clip.source
        else {
            return None;
        };
        let item = project.media(*media)?;
        let is_image = item.info.kind() == Some(MediaKind::Image);
        let max_size = Some(
            self.camera_sizes
                .get(&clip_id)
                .copied()
                .unwrap_or(self.max_size),
        );
        let frames = match self.clips.entry(clip_id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let mut decoder = match VideoDecoder::open(&item.path, *video_stream) {
                    Ok(decoder) => decoder,
                    Err(error) => {
                        log::warn!("export: {}: {error}", item.path.display());
                        if item.path.is_file() && self.unreadable.is_none() {
                            self.unreadable = Some((item.path.clone(), error.to_string()));
                        }
                        return None;
                    }
                };
                decoder.set_max_output_size(max_size);
                decoder.set_premultiplied(true);
                entry.insert(ClipFrames {
                    decoder,
                    max_size,
                    last: None,
                    stills: Stills::new(item.path.clone(), *video_stream),
                })
            }
        };
        if frames.max_size != max_size {
            frames.decoder.set_max_output_size(max_size);
            frames.max_size = max_size;
            // The same source timestamp can now require a different conversion.
            frames.last = None;
        }
        let patch = StillPatch::of(project, clip);
        // The frame shown last can be shown again if it has the same region.
        let shown = frames.last.as_ref().filter(|last| last.patch == patch);
        if is_image && let Some(last) = shown {
            return Some(last.image.clone());
        }
        let shown = shown.map(|last| last.pts);
        let st = request.as_ref().map_or_else(
            || source_time(project, clip, t),
            |request| request.map.at(t),
        );
        match frames.decoder.frame_at_or_same(st, shown) {
            Ok(Some(FrameAt::New(mut f))) => {
                if let Some(patch) = &patch {
                    frames.stills.apply(&mut f, patch, max_size);
                }
                frames.last = Some(Shown {
                    pts: f.pts,
                    patch,
                    image: ImageData {
                        key: clip_id.0,
                        serial: ImageData::next_serial(),
                        width: f.width,
                        height: f.height,
                        rgba: Arc::new(f.rgba),
                    },
                });
            }
            Ok(Some(FrameAt::Same) | None) => {}
            Err(err) => log::warn!("export: decoding failed: {err}"),
        }
        frames.last.as_ref().map(|last| last.image.clone())
    }

    /// Frees decoders of clips that are no longer visible.
    pub fn retain_visible(&mut self, visible: &[ClipId]) {
        let mut retired = 0;
        self.clips.retain(|id, frames| {
            let keep = visible.contains(id);
            if !keep {
                retired += frames.conversions();
            }
            keep
        });
        self.retired += retired;
    }

    /// Number of pictures converted from decoded frames so far (diagnostics: shows
    /// that frames are reused).
    pub fn conversions(&self) -> u64 {
        self.retired
            + self
                .clips
                .values()
                .map(ClipFrames::conversions)
                .sum::<u64>()
    }
}

enum Sink {
    Media(Box<MediaWriter>),
    Gif(GifWriter),
}

fn export_video(
    project: &Project,
    job: &ExportJob,
    gpu: Option<&GpuContext>,
    cancel: &AtomicBool,
    writer: WriterContext<'_>,
    total: u64,
    mut progress: impl FnMut(Progress),
) -> Result<(), ExportError> {
    let pass = writer.pass;
    let chapter_list = writer.chapters;
    let subtitles = match job.captions {
        crate::captions::CaptionExport::Soft | crate::captions::CaptionExport::Ass => {
            let mkv = job.mux.container == ct_media::Container::Matroska;
            let codec = if job.captions == crate::captions::CaptionExport::Ass {
                ct_media::SubtitleCodec::Ass
            } else if mkv {
                ct_media::SubtitleCodec::Srt
            } else {
                ct_media::SubtitleCodec::MovText
            };
            Some(crate::captions::subtitle_track(project, job.range, codec))
        }
        _ => None,
    };
    let mut without_captions;
    let project = if job.captions != crate::captions::CaptionExport::BurnIn {
        without_captions = project.clone();
        crate::nested_captions::clear(&mut without_captions.timeline);
        &without_captions
    } else {
        project
    };
    let owned;
    let gpu = match gpu {
        Some(g) => g,
        None => {
            owned = headless_device().map_err(|e| ExportError::Gpu(e.to_string()))?;
            &owned
        }
    };
    // Even dimensions for chroma subsampling.
    let size = [job.size[0].max(2) & !1, job.size[1].max(2) & !1];
    validate_target(size, gpu)?;
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, size);

    let (mut sink, audio) = match &job.kind {
        ExportKind::Video {
            encoder,
            rate,
            preset,
            keyframe_interval,
            audio,
            software_fallback,
            ..
        } => {
            let video = VideoSettings {
                encoder: encoder.clone(),
                width: size[0],
                height: size[1],
                frame_rate: job.frame_rate,
                rate: *rate,
                keyframe_interval: *keyframe_interval,
                preset: preset.clone(),
            };
            let options = ct_media::WriterOptions {
                mux: Some(job.mux),
                pass: pass.clone(),
                movie_timescale: writer.movie_timescale,
                metadata: writer.metadata.to_vec(),
                ..Default::default()
            };
            let open = |video: &VideoSettings| {
                MediaWriter::create_with_options(
                    &job.path,
                    Some(video),
                    audio.as_ref(),
                    chapter_list,
                    subtitles.as_ref(),
                    &options,
                )
            };
            let writer = match open(&video) {
                Ok(writer) => writer,
                Err(error)
                    if software_fallback.is_some()
                        && ["_nvenc", "_amf", "_qsv"]
                            .iter()
                            .any(|suffix| encoder.ends_with(suffix)) =>
                {
                    let fallback = software_fallback.as_ref().unwrap();
                    log::warn!(
                        "opening {encoder} failed ({error}); using software encoder {}",
                        fallback.encoder
                    );
                    let software = VideoSettings {
                        encoder: fallback.encoder.clone(),
                        rate: fallback.rate,
                        preset: fallback.preset.clone(),
                        ..video
                    };
                    open(&software)?
                }
                Err(error) => return Err(error.into()),
            };
            (Sink::Media(Box::new(writer)), audio.clone())
        }
        ExportKind::Gif => (
            Sink::Gif(GifWriter::create(
                &job.path,
                size[0],
                size[1],
                job.frame_rate,
            )?),
            None,
        ),
        ExportKind::Audio(_) => unreachable!("handled by export_audio"),
    };

    let mut frames = ExportFrames::new((size[0] * 2, size[1] * 2));
    let mut mixer = audio.as_ref().map(|a| {
        // Each accepted export measures its immutable source snapshot afresh.
        let mut mixer = OfflineMixer::new(Arc::new(project.clone()), a.sample_rate)
            .with_analysis(crate::audio_analysis::AudioAnalysis::new());
        mixer.prepare(job.range);
        (mixer, a.sample_rate, a.channels)
    });
    let mut levels = levels::Levels::new(project)?;
    let mut samples_done: i64 = 0;
    let mut audio_buf = Vec::new();

    let pixel_scale = fit::pixel_scale(project.settings.canvas, size, job.fit);
    let mut scene_cache = SceneCache::new();
    scene_cache.set_max_texture_dimension(gpu.device.limits().max_texture_dimension_2d);
    let no_masks;
    let background_masks = match writer.background_masks {
        Some(masks) => masks,
        None => {
            no_masks = crate::background_masks::BackgroundMasks::none();
            &no_masks
        }
    };
    let started = Instant::now();
    for i in 0..total {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let t = job.range.0 + job.frame_rate.time_of_frame(i as i64);
        let visible: Vec<ClipId> = crate::nested::frames(project, t)
            .into_iter()
            .map(|request| request.id)
            .collect();
        frames.retain_visible(&visible);
        frames.prepare_camera(
            project,
            t,
            decode_scale(project.settings.canvas, size, job.fit),
            gpu.device.limits().max_texture_dimension_2d,
        );
        let scene = levels.scene(project, t, cancel, |audio_frame| {
            build_scene_with_options(
                project,
                t,
                pixel_scale,
                &mut scene_cache,
                |id| frames.frame(project, id, t),
                SceneOptions {
                    audio_frame,
                    background_masks: Some(background_masks),
                    ..Default::default()
                },
            )
        })?;
        if let Some(error) = scene_cache.sample_error() {
            return Err(error.into());
        }
        if let Some(error) = frames.take_failure() {
            return Err(error);
        }
        if let Some(unavailable) = background_masks.take_unavailable() {
            return Err(ExportError::BackgroundMaskUnavailable { unavailable });
        }
        background_masks.finish_frame();
        let mut scene = fit_scene(scene, size, job.fit);
        fit::constrain_rasters(&mut scene, gpu.device.limits().max_texture_dimension_2d);
        compositor
            .render_checked(&scene, &target)
            .map_err(|error| ExportError::Gpu(error.to_string()))?;
        let mut rgba = target
            .try_read_rgba(&gpu.device, &gpu.queue)
            .map_err(|error| ExportError::Gpu(error.to_string()))?;
        match &mut sink {
            Sink::Media(w) => w.write_video(&rgba, size[0], size[1])?,
            Sink::Gif(g) => {
                // GIF colors are straight: partly transparent pixels that the
                // palette keeps opaque must not come out darkened.
                if rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] < 255) {
                    ct_media::unpremultiply(&mut rgba);
                }
                g.write_frame(&rgba)?
            }
        }

        // Audio up to the end of this frame.
        if let (Some((mixer, rate, channels)), Sink::Media(writer)) = (&mut mixer, &mut sink) {
            let frame_end = job
                .frame_rate
                .time_of_frame(i as i64 + 1)
                .min(job.range.1 - job.range.0);
            let until = frame_end.to_samples(*rate);
            let count = (until - samples_done).max(0) as usize;
            if count > 0 {
                audio_buf.resize(count * 2, 0.0);
                mixer
                    .render_interruptible(
                        job.range.0 + Time::from_samples(samples_done, *rate),
                        &mut audio_buf,
                        || cancel.load(Ordering::Relaxed),
                    )
                    .map_err(|_| ExportError::Cancelled)?;
                if cancel.load(Ordering::Relaxed) {
                    return Err(ExportError::Cancelled);
                }
                write_mix(writer, &audio_buf, *channels)?;
                samples_done = until;
            }
        }
        progress(Progress {
            done: i + 1,
            total,
            elapsed: started.elapsed(),
        });
    }
    match sink {
        Sink::Media(w) => w.finish()?,
        Sink::Gif(g) => g.finish()?,
    }
    Ok(())
}

fn export_audio(
    project: &Project,
    job: &ExportJob,
    settings: &AudioSettings,
    cancel: &AtomicBool,
    writer: WriterContext<'_>,
    mut progress: impl FnMut(Progress),
) -> Result<(), ExportError> {
    let mut writer = MediaWriter::create_with_options(
        &job.path,
        None,
        Some(settings),
        writer.chapters,
        None,
        &ct_media::WriterOptions {
            mux: Some(job.mux),
            movie_timescale: writer.movie_timescale,
            metadata: writer.metadata.to_vec(),
            ..Default::default()
        },
    )?;
    let rate = settings.sample_rate;
    // Each accepted export measures its immutable source snapshot afresh.
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), rate)
        .with_analysis(crate::audio_analysis::AudioAnalysis::new());
    mixer.prepare(job.range);
    let total_samples = (job.range.1 - job.range.0).to_samples(rate);
    let total = (total_samples as u64).div_ceil(AUDIO_BLOCK as u64);
    let started = Instant::now();
    let mut buf = vec![0.0f32; AUDIO_BLOCK * 2];
    let mut done: i64 = 0;
    let mut block = 0;
    while done < total_samples {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let count = (total_samples - done).min(AUDIO_BLOCK as i64) as usize;
        mixer
            .render_interruptible(
                job.range.0 + Time::from_samples(done, rate),
                &mut buf[..count * 2],
                || cancel.load(Ordering::Relaxed),
            )
            .map_err(|_| ExportError::Cancelled)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        write_mix(&mut writer, &buf[..count * 2], settings.channels)?;
        done += count as i64;
        block += 1;
        progress(Progress {
            done: block,
            total,
            elapsed: started.elapsed(),
        });
    }
    writer.finish()?;
    Ok(())
}

fn write_mix(writer: &mut MediaWriter, stereo: &[f32], channels: u16) -> Result<(), ExportError> {
    if channels == 1 {
        let mono = stereo
            .as_chunks::<2>()
            .0
            .iter()
            .map(|frame| (frame[0] + frame[1]) * 0.5)
            .collect::<Vec<_>>();
        writer.write_audio(&mono)?;
    } else {
        writer.write_audio(stereo)?;
    }
    Ok(())
}

/// Renders the composition at `t` as tightly packed RGBA (for "export frame").
pub fn render_frame(
    project: &Project,
    t: Time,
    size: [u32; 2],
    gpu: Option<&GpuContext>,
) -> Result<Vec<u8>, ExportError> {
    render_frame_with_fit(project, t, size, OutputFit::Contain, gpu)
}

/// Renders a frame with the same framing policy used by video exports.
pub fn render_frame_with_fit(
    project: &Project,
    t: Time,
    size: [u32; 2],
    fit: OutputFit,
    gpu: Option<&GpuContext>,
) -> Result<Vec<u8>, ExportError> {
    render_frame_with_fit_interruptible(project, t, size, fit, gpu, &AtomicBool::new(false))
}

/// Cancellable frame rendering for background PNG jobs. Native I/O and synchronous
/// loudness measurement keep their existing cooperative-cancellation limits.
pub fn render_frame_with_fit_interruptible(
    project: &Project,
    t: Time,
    size: [u32; 2],
    fit: OutputFit,
    gpu: Option<&GpuContext>,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, ExportError> {
    render_frame_with_masks(
        project,
        t,
        size,
        fit,
        gpu,
        cancel,
        &crate::background_masks::BackgroundMasks::none(),
    )
}

/// [`render_frame_with_fit_interruptible`] with the masks of clips that remove their
/// background. A visible clip without its mask refuses the frame.
pub fn render_frame_with_masks(
    project: &Project,
    t: Time,
    size: [u32; 2],
    fit: OutputFit,
    gpu: Option<&GpuContext>,
    cancel: &AtomicBool,
    background_masks: &crate::background_masks::BackgroundMasks,
) -> Result<Vec<u8>, ExportError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(ExportError::Cancelled);
    }
    validate_visual_audio_sources(project)?;
    let mut levels = levels::Levels::new(project)?;
    let owned;
    let gpu = match gpu {
        Some(g) => g,
        None => {
            owned = headless_device().map_err(|e| ExportError::Gpu(e.to_string()))?;
            &owned
        }
    };
    validate_target(size, gpu)?;
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, size);
    let mut frames = ExportFrames::new((size[0] * 2, size[1] * 2));
    let pixel_scale = fit::pixel_scale(project.settings.canvas, size, fit);
    frames.prepare_camera(
        project,
        t,
        decode_scale(project.settings.canvas, size, fit),
        gpu.device.limits().max_texture_dimension_2d,
    );
    let mut scene_cache = SceneCache::new();
    scene_cache.set_max_texture_dimension(gpu.device.limits().max_texture_dimension_2d);
    if cancel.load(Ordering::Relaxed) {
        return Err(ExportError::Cancelled);
    }
    let scene = levels.scene(project, t, cancel, |audio_frame| {
        build_scene_with_options(
            project,
            t,
            pixel_scale,
            &mut scene_cache,
            |id| frames.frame(project, id, t),
            SceneOptions {
                audio_frame,
                background_masks: Some(background_masks),
                ..Default::default()
            },
        )
    })?;
    if let Some(error) = scene_cache.sample_error() {
        return Err(error.into());
    }
    if let Some(error) = frames.take_failure() {
        return Err(error);
    }
    if let Some(unavailable) = background_masks.take_unavailable() {
        return Err(ExportError::BackgroundMaskUnavailable { unavailable });
    }
    let mut scene = fit_scene(scene, size, fit);
    fit::constrain_rasters(&mut scene, gpu.device.limits().max_texture_dimension_2d);
    compositor
        .render_checked(&scene, &target)
        .map_err(|error| ExportError::Gpu(error.to_string()))?;
    let rgba = target
        .try_read_rgba(&gpu.device, &gpu.queue)
        .map_err(|error| ExportError::Gpu(error.to_string()))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(ExportError::Cancelled);
    }
    Ok(rgba)
}

fn validate_target(size: [u32; 2], gpu: &GpuContext) -> Result<(), ExportError> {
    let limit = gpu.device.limits().max_texture_dimension_2d;
    if size.iter().any(|side| *side == 0 || *side > limit) {
        return Err(ExportError::Gpu(format!(
            "output dimensions exceed the GPU texture limit ({limit})"
        )));
    }
    Ok(())
}

fn decode_scale(canvas: [u32; 2], size: [u32; 2], fit: OutputFit) -> [f32; 2] {
    if fit == OutputFit::Stretch {
        [
            size[0] as f32 / canvas[0].max(1) as f32,
            size[1] as f32 / canvas[1].max(1) as f32,
        ]
    } else {
        [fit::pixel_scale(canvas, size, fit); 2]
    }
}
