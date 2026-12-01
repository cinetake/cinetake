use super::*;
use crate::{
    Container, MediaWriter, MuxOptions, RateControl, VideoDecoder, VideoSettings, WriterOptions,
};
use ct_model::FrameRate;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

struct OwnedOutput(Option<PathBuf>);
impl Drop for OwnedOutput {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Creates a new working video without overwriting anything. Only success returns
/// an index; the caller publishes the validated bundle/manifest afterwards.
/// The path must be inside the caller's private staging namespace. A progress
/// callback is observation only; it must not replace that owned path.
///
/// Byte limits are observed after each frame and trailer. FFmpeg may buffer output
/// internally; one encode/trailer operation can overshoot before rejection and
/// cleanup. This is not a physical disk reservation or native interrupt deadline.
pub fn generate(
    source: &Path,
    source_stream: usize,
    video_path: &Path,
    limits: Limits,
    cancel: &dyn Fn() -> bool,
    progress: impl FnMut(Progress),
) -> Result<ProxyIndex> {
    generate_with_checkpoints(
        source,
        source_stream,
        video_path,
        limits,
        cancel,
        progress,
        |_| Ok(()),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Checkpoint {
    AfterFinish,
    VerificationFrame(usize),
    AfterSync,
}

// A job-local observation seam after actual native phases. Public generation
// has no injected behavior; tests can prove cleanup without global fault state.
fn generate_with_checkpoints(
    source: &Path,
    source_stream: usize,
    video_path: &Path,
    limits: Limits,
    cancel: &dyn Fn() -> bool,
    progress: impl FnMut(Progress),
    checkpoint: impl FnMut(Checkpoint) -> Result<()>,
) -> Result<ProxyIndex> {
    generate_profile_with_checkpoints(
        source,
        source_stream,
        video_path,
        Profile::default(),
        limits,
        cancel,
        progress,
        checkpoint,
    )
}

/// Generates an explicit preview representation without changing source identity.
pub fn generate_with_profile(
    source: &Path,
    source_stream: usize,
    video_path: &Path,
    profile: Profile,
    limits: Limits,
    cancel: &dyn Fn() -> bool,
    progress: impl FnMut(Progress),
) -> Result<ProxyIndex> {
    generate_profile_with_checkpoints(
        source,
        source_stream,
        video_path,
        profile,
        limits,
        cancel,
        progress,
        |_| Ok(()),
    )
}

#[allow(clippy::too_many_arguments)]
fn generate_profile_with_checkpoints(
    source: &Path,
    source_stream: usize,
    video_path: &Path,
    profile: Profile,
    limits: Limits,
    cancel: &dyn Fn() -> bool,
    mut progress: impl FnMut(Progress),
    mut checkpoint: impl FnMut(Checkpoint) -> Result<()>,
) -> Result<ProxyIndex> {
    check_cancel(cancel)?;
    if limits.max_frames == 0 || limits.max_frames > MAX_FRAMES {
        return Err(ProxyError::FrameLimit);
    }
    if limits.max_output_bytes == 0 {
        return Err(ProxyError::ByteLimit);
    }
    let metadata = crate::probe(source)?;
    if metadata.is_still_image {
        return Err(ProxyError::Unsupported("still image"));
    }
    if !metadata
        .video
        .iter()
        .any(|video| video.index == source_stream)
    {
        return Err(crate::MediaError::BadStream(source_stream).into());
    }
    check_cancel(cancel)?;
    let mut decoder = VideoDecoder::open_observed(source, Some(source_stream), false)?;
    decoder.set_premultiplied(true);
    let source_size = decoder.source_size();
    let maximum = profile.max_size();
    decoder.set_max_output_size(Some((maximum[0], maximum[1])));
    let mut first = decoder
        .next_observed_frame(cancel)
        .map_err(media_error)?
        .ok_or(ProxyError::Unsupported("empty video"))?;
    check_cancel(cancel)?;
    // A pre-existing output, including the original itself or an alias, is never
    // opened for writing. Arm cleanup only after this reservation succeeds.
    drop(
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(video_path)?,
    );
    let mut output = OwnedOutput(Some(video_path.to_owned()));
    let mut writer = MediaWriter::create_with_options(
        video_path,
        Some(&VideoSettings {
            encoder: "ffv1".into(),
            width: first.width,
            height: first.height,
            frame_rate: FrameRate::new(100, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        }),
        None,
        &[],
        None,
        &WriterOptions {
            mux: Some(MuxOptions {
                container: Container::Matroska,
                fast_start: false,
            }),
            preserve_alpha: true,
            ..Default::default()
        },
    )?;
    let mut index = ProxyIndex {
        alpha: false,
        profile,
        source_stream,
        source_size: [source_size.0, source_size.1],
        proxy_size: [first.width, first.height],
        tolerance: decoder.source_tolerance(),
        video_bytes: 0,
        pts: Vec::new(),
    };
    loop {
        check_cancel(cancel)?;
        if index.pts.len() == limits.max_frames {
            return Err(ProxyError::FrameLimit);
        }
        index
            .pts
            .try_reserve(1)
            .map_err(|_| ProxyError::Allocation)?;
        index.alpha |= first
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] != 255);
        // Shrinking has already happened in premultiplied space. Store straight
        // RGBA so every normal preview decoder premultiplies exactly once.
        crate::alpha::unpremultiply(&mut first.rgba);
        writer.write_video(&first.rgba, first.width, first.height)?;
        index.pts.push(first.pts);
        let output_bytes = std::fs::metadata(video_path)?.len();
        if output_bytes > limits.max_output_bytes {
            return Err(ProxyError::ByteLimit);
        }
        progress(Progress {
            frames: index.pts.len(),
            output_bytes,
            source_time: first.pts,
        });
        first = match decoder.next_observed_frame(cancel).map_err(media_error)? {
            Some(frame) => frame,
            None => break,
        };
    }
    check_cancel(cancel)?;
    writer.finish()?;
    checkpoint(Checkpoint::AfterFinish)?;
    check_cancel(cancel)?;
    index.video_bytes = std::fs::metadata(video_path)?.len();
    if index.video_bytes > limits.max_output_bytes {
        return Err(ProxyError::ByteLimit);
    }
    index.validate()?;
    // Verify the actual stored count, exact ordinal clock, fixed dimensions and
    // explicit alpha contract before returning any publishable index.
    let mut stored = VideoDecoder::open_observed(video_path, Some(0), false)?;
    for ordinal in 0..index.frame_count() {
        let frame = stored
            .next_observed_frame(cancel)
            .map_err(media_error)?
            .ok_or(ProxyError::Index("stored video ends early"))?;
        if frame.pts != storage_time(ordinal)
            || [frame.width, frame.height] != index.proxy_size
            || (!index.alpha
                && frame
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] != 255))
        {
            return Err(ProxyError::Index("stored clock, dimensions or alpha"));
        }
        checkpoint(Checkpoint::VerificationFrame(ordinal))?;
    }
    if stored
        .next_observed_frame(cancel)
        .map_err(media_error)?
        .is_some()
    {
        return Err(ProxyError::Index("extra stored pictures"));
    }
    drop(stored);
    check_cancel(cancel)?;
    OpenOptions::new()
        .write(true)
        .open(video_path)?
        .sync_all()?;
    checkpoint(Checkpoint::AfterSync)?;
    check_cancel(cancel)?;
    output.0 = None;
    Ok(index)
}

fn media_error(error: crate::MediaError) -> ProxyError {
    match error {
        crate::MediaError::Cancelled => ProxyError::Cancelled,
        error => ProxyError::Media(error),
    }
}

#[cfg(test)]
mod late_tests;
