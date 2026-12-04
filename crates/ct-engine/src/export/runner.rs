//! A private staging directory owns all output and pass statistics until publication.

use super::*;
use ct_media::{Container, EncoderPass};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Workspace(PathBuf);
impl Workspace {
    fn new(path: &std::path::Path) -> Result<Self, ExportError> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        std::fs::create_dir_all(parent).map_err(MediaError::from)?;
        for _ in 0..128 {
            let root = parent.join(format!(
                ".ct-export-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&root) {
                Ok(()) => return Ok(Self(root)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(MediaError::from(error).into()),
            }
        }
        Err(MediaError::Unsupported("cannot reserve export workspace".into()).into())
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn export(
    project: &Project,
    job: &ExportJob,
    gpu: Option<&GpuContext>,
    cancel: &AtomicBool,
    progress: impl FnMut(Progress),
) -> Result<(), ExportError> {
    export_resolved(project, job, gpu, cancel, None, None, progress)
}

/// Runs the exporter with the masks of clips that remove their background, and
/// optionally a captured chapter list as [`export_with_chapters`] does. A visible clip
/// whose mask is missing or unreadable refuses the export
/// ([`ExportError::BackgroundMaskUnavailable`]); without this entry point every such
/// clip does.
pub fn export_with_background_masks(
    project: &Project,
    job: &ExportJob,
    gpu: Option<&GpuContext>,
    cancel: &AtomicBool,
    chapter_list: Option<&[Chapter]>,
    background_masks: &crate::background_masks::BackgroundMasks,
    progress: impl FnMut(Progress),
) -> Result<(), ExportError> {
    if let Some(chapters) = chapter_list {
        validate_captured_chapters(job, chapters)?;
    }
    export_resolved(
        project,
        job,
        gpu,
        cancel,
        chapter_list,
        Some(background_masks),
        progress,
    )
}

/// Runs the ordinary exporter with a captured, already localized chapter list.
/// Chapter clocks are relative to the requested range; no marker rewriting or
/// title fallback is performed. MP4/MOV gets an exact flick movie/edit clock.
/// Existing `export` keeps its previous policy and native clock default.
pub fn export_with_chapters(
    project: &Project,
    job: &ExportJob,
    gpu: Option<&GpuContext>,
    cancel: &AtomicBool,
    chapter_list: &[Chapter],
    progress: impl FnMut(Progress),
) -> Result<(), ExportError> {
    validate_captured_chapters(job, chapter_list)?;
    export_resolved(
        project,
        job,
        gpu,
        cancel,
        Some(chapter_list),
        None,
        progress,
    )
}

fn validate_captured_chapters(job: &ExportJob, chapters: &[Chapter]) -> Result<(), ExportError> {
    let duration = i128::from(job.range.1.0) - i128::from(job.range.0.0);
    if duration <= 0
        || duration > i128::from(i64::MAX)
        || (!job.chapters && !chapters.is_empty())
        || chapters.iter().any(|chapter| {
            chapter.start < Time::ZERO
                || chapter.end <= chapter.start
                || i128::from(chapter.end.0) > duration
        })
        || chapters
            .windows(2)
            .any(|pair| pair[0].start >= pair[1].start || pair[0].end > pair[1].start)
    {
        return Err(MediaError::Unsupported("invalid captured chapter clocks".into()).into());
    }
    Ok(())
}

fn export_resolved(
    project: &Project,
    job: &ExportJob,
    gpu: Option<&GpuContext>,
    cancel: &AtomicBool,
    captured_chapters: Option<&[Chapter]>,
    background_masks: Option<&crate::background_masks::BackgroundMasks>,
    mut progress: impl FnMut(Progress),
) -> Result<(), ExportError> {
    validate(job)?;
    let frames = match job.kind {
        ExportKind::Audio(_) => {
            checked_duration(job.range)?;
            0
        }
        // The ordinary media sink tracks packet ends even for video-only output.
        ExportKind::Video { .. } => checked_video_frame_count(job.range, job.frame_rate, true)?,
        ExportKind::Gif => checked_video_frame_count(job.range, job.frame_rate, false)?,
    };
    if cancel.load(Ordering::Relaxed) {
        return Err(ExportError::Cancelled);
    }
    if !matches!(job.kind, ExportKind::Audio(_)) {
        validate_visual_audio_sources(project)?;
    }
    let ordinary_chapters;
    let chapter_list = match captured_chapters {
        Some(chapters) => chapters,
        None => {
            ordinary_chapters = if matches!(job.kind, ExportKind::Gif) {
                Vec::new()
            } else {
                super::chapters(project, job)
            };
            &ordinary_chapters
        }
    };
    // What the file says about synthetic media in it: computed from the project as
    // it is, for exactly what this job exports, before anything is rendered.
    let metadata = if job.mark_synthetic {
        super::marking::of_job(project, job).tags()
    } else {
        Vec::new()
    };
    let movie_timescale = (captured_chapters.is_some()
        && matches!(job.mux.container, Container::Mp4 | Container::Mov))
    .then_some(ct_model::time::TICKS_PER_SECOND as u32);
    let workspace = Workspace::new(&job.path)?;
    let mut output = job.clone();
    let extension = match job.mux.container {
        Container::Matroska => "mkv",
        value => value.format_name(),
    };
    output.path = workspace.0.join(format!("output.{extension}"));
    let two = matches!(
        job.kind,
        ExportKind::Video {
            passes: PassMode::Two,
            ..
        }
    );
    let started = Instant::now();
    let stats = workspace.0.join("pass.log");
    if two {
        let mut analysis = output.clone();
        analysis.path = workspace.0.join("analysis.tmp");
        analysis.chapters = false;
        if analysis.captions != crate::captions::CaptionExport::BurnIn {
            analysis.captions = crate::captions::CaptionExport::Off;
        }
        if let ExportKind::Video { audio, .. } = &mut analysis.kind {
            *audio = None;
        }
        export_inner(
            project,
            &analysis,
            gpu,
            cancel,
            WriterContext {
                pass: &EncoderPass::First(stats.clone()),
                chapters: &[],
                movie_timescale,
                metadata: &[],
                background_masks,
            },
            frames,
            |p| {
                progress(Progress {
                    done: p.done,
                    total: frames * 2,
                    elapsed: started.elapsed(),
                })
            },
        )?;
    }
    let pass = if two {
        EncoderPass::Second(stats)
    } else {
        EncoderPass::Single
    };
    if cancel.load(Ordering::Relaxed) {
        return Err(ExportError::Cancelled);
    }
    export_inner(
        project,
        &output,
        gpu,
        cancel,
        WriterContext {
            pass: &pass,
            chapters: chapter_list,
            movie_timescale,
            metadata: &metadata,
            background_masks,
        },
        frames,
        |p| {
            progress(Progress {
                done: p.done + if two { frames } else { 0 },
                total: if two { frames * 2 } else { p.total },
                elapsed: started.elapsed(),
            })
        },
    )?;
    if cancel.load(Ordering::Relaxed) {
        return Err(ExportError::Cancelled);
    }
    std::fs::rename(&output.path, &job.path).map_err(MediaError::from)?;
    Ok(())
}

fn validate(job: &ExportJob) -> Result<(), ExportError> {
    job.mux.validate()?;
    if matches!(job.kind, ExportKind::Gif) && job.mux.container != Container::Gif {
        return Err(MediaError::Unsupported("GIF export requires the GIF container".into()).into());
    }
    if job.range.1 <= job.range.0 {
        return Err(ExportError::Empty);
    }
    if job.frame_rate.num == 0
        || job.frame_rate.den == 0
        || job.frame_rate.num > i32::MAX as u32
        || job.frame_rate.den > i32::MAX as u32
    {
        return Err(MediaError::Unsupported("invalid output frame rate".into()).into());
    }
    if !matches!(job.kind, ExportKind::Audio(_))
        && (job.size.iter().any(|v| *v < 2 || *v > 16384) || job.size.iter().any(|v| v % 2 != 0))
    {
        return Err(MediaError::Unsupported(
            "output dimensions must be even and between 2 and 16384".into(),
        )
        .into());
    }
    if let ExportKind::Video {
        encoder,
        rate,
        passes,
        software_fallback,
        ..
    } = &job.kind
    {
        rate.validate()?;
        if *passes == PassMode::Two
            && (!ct_media::supports_two_pass(encoder)
                || !matches!(rate, RateControl::Vbr { .. } | RateControl::Bitrate { .. }))
        {
            return Err(MediaError::Unsupported(
                "two-pass requires supported software encoding and VBR".into(),
            )
            .into());
        }
        if let Some(fallback) = software_fallback {
            fallback.rate.validate()?;
        }
    }
    let audio = match &job.kind {
        ExportKind::Audio(audio) => Some(audio),
        ExportKind::Video { audio, .. } => audio.as_ref(),
        ExportKind::Gif => None,
    };
    if audio.is_some_and(|audio| audio.sample_rate == 0 || !matches!(audio.channels, 1 | 2)) {
        return Err(MediaError::Unsupported(
            "audio export requires mono or stereo and a positive sample rate".into(),
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod captured_chapter_tests {
    use super::*;

    fn job() -> ExportJob {
        ExportJob {
            captions: crate::captions::CaptionExport::Off,
            mux: ct_media::MuxOptions::default(),
            fit: crate::export::OutputFit::Contain,
            path: PathBuf::from("unused.mp4"),
            range: (Time::from_seconds(2.0), Time::from_seconds(5.0)),
            size: [32, 32],
            frame_rate: FrameRate::FPS_30,
            kind: ExportKind::Gif,
            chapters: true,
            mark_synthetic: true,
        }
    }

    #[test]
    fn captured_chapter_intervals_refuse_outside_overlap_and_unrepresentable_ranges() {
        let job = job();
        let chapter = Chapter {
            start: Time::from_millis(125),
            end: Time::from_seconds(3.0),
            title: "Kapitel · 字幕".into(),
        };
        assert!(validate_captured_chapters(&job, std::slice::from_ref(&chapter)).is_ok());
        for (start, end) in [
            (Time(-1), Time(1)),
            (Time(2), Time(2)),
            (Time(0), Time::from_millis(3_001)),
        ] {
            let bad = Chapter {
                start,
                end,
                title: String::new(),
            };
            assert!(validate_captured_chapters(&job, &[bad]).is_err());
        }
        assert!(validate_captured_chapters(&job, &[chapter.clone(), chapter]).is_err());
        let mut disabled = job.clone();
        disabled.chapters = false;
        assert!(validate_captured_chapters(&disabled, &[]).is_ok());
        let mut extreme = job;
        extreme.range = (Time(i64::MIN), Time(i64::MAX));
        assert!(validate_captured_chapters(&extreme, &[]).is_err());
    }
}
