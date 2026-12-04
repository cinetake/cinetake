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

/// The part of the source a derived video holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// Source time range whose pictures are stored: every picture shown at some time
    /// in `start..end` (decoder timestamp tolerance included).
    pub start: Time,
    pub end: Time,
    /// How long before `start` decoding begins: these pictures are derived (a
    /// recurrent derivation settles on them) but not stored.
    pub lead: Time,
}

/// Generates an indexed video derived picture by picture from the source: `derive`
/// receives each decoded picture (straight RGBA, at most the profile's size, in
/// decoding order) and replaces its pixels in place, keeping its size. The stored
/// pictures keep the source's timestamps through the index, so a [`ProxyDecoder`]
/// returns, for any source time, the picture derived from the source picture an
/// original decoder shows at that time (for example a background removal mask).
/// Storage, limits, cleanup and verification are those of [`generate_with_profile`].
#[allow(clippy::too_many_arguments)]
pub fn generate_derived(
    source: &Path,
    source_stream: usize,
    video_path: &Path,
    profile: Profile,
    limits: Limits,
    cancel: &dyn Fn() -> bool,
    progress: impl FnMut(Progress),
    derive: impl FnMut(&mut crate::VideoFrame) -> Result<()>,
) -> Result<ProxyIndex> {
    generate_derived_with_checkpoints(
        source,
        source_stream,
        video_path,
        profile,
        limits,
        cancel,
        progress,
        |_| Ok(()),
        None,
        derive,
    )
}

/// [`generate_derived`] for the pictures shown during `span` only. Decoding starts
/// at the key picture before `span.start - span.lead`; every decoded picture up to
/// the last stored one goes through `derive`, in order. The index holds the stored
/// pictures, so a [`ProxyDecoder`] serves source times inside the span; times outside
/// it map to the nearest stored picture and must not be asked for.
#[allow(clippy::too_many_arguments)]
pub fn generate_derived_span(
    source: &Path,
    source_stream: usize,
    video_path: &Path,
    profile: Profile,
    span: Span,
    limits: Limits,
    cancel: &dyn Fn() -> bool,
    progress: impl FnMut(Progress),
    derive: impl FnMut(&mut crate::VideoFrame) -> Result<()>,
) -> Result<ProxyIndex> {
    if span.end <= span.start || span.lead < Time::ZERO {
        return Err(ProxyError::Unsupported("empty derived span"));
    }
    generate_derived_with_checkpoints(
        source,
        source_stream,
        video_path,
        profile,
        limits,
        cancel,
        progress,
        |_| Ok(()),
        Some(span),
        derive,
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
    progress: impl FnMut(Progress),
    checkpoint: impl FnMut(Checkpoint) -> Result<()>,
) -> Result<ProxyIndex> {
    generate_derived_with_checkpoints(
        source,
        source_stream,
        video_path,
        profile,
        limits,
        cancel,
        progress,
        checkpoint,
        None,
        |_| Ok(()),
    )
}

#[allow(clippy::too_many_arguments)]
fn generate_derived_with_checkpoints(
    source: &Path,
    source_stream: usize,
    video_path: &Path,
    profile: Profile,
    limits: Limits,
    cancel: &dyn Fn() -> bool,
    mut progress: impl FnMut(Progress),
    mut checkpoint: impl FnMut(Checkpoint) -> Result<()>,
    span: Option<Span>,
    mut derive: impl FnMut(&mut crate::VideoFrame) -> Result<()>,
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
    if let Some(span) = span {
        decoder
            .seek((span.start - span.lead).max(Time::ZERO))
            .map_err(media_error)?;
    }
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
    // Pictures shown at a time in `start..end`, with the decoders' tolerance.
    let tolerance = index.tolerance;
    let (keep_from, keep_until) = match span {
        Some(span) => (span.start - tolerance, span.end + tolerance),
        None => (Time(i64::MIN), Time(i64::MAX)),
    };
    // A derived picture waits for the next one: it is shown until that one's time,
    // which decides whether it is shown inside the span.
    let mut waiting: Option<crate::VideoFrame> = None;
    loop {
        check_cancel(cancel)?;
        // Derived pictures start from straight colors; unpremultiplying them again
        // leaves opaque pixels unchanged.
        let size = (first.width, first.height);
        crate::alpha::unpremultiply(&mut first.rgba);
        derive(&mut first)?;
        if (first.width, first.height) != size
            || first.rgba.len() != size.0 as usize * size.1 as usize * 4
        {
            return Err(ProxyError::Unsupported("derived picture changed size"));
        }
        check_cancel(cancel)?;
        let reached = first.pts;
        if let Some(previous) = waiting.take()
            && previous.pts < keep_until
            && reached > keep_from
        {
            let shown = previous.pts;
            store(&mut writer, &mut index, &limits, video_path, previous)?;
            progress(Progress {
                frames: index.pts.len(),
                output_bytes: std::fs::metadata(video_path)?.len(),
                source_time: shown,
            });
        } else if reached < keep_from {
            // One report per stored picture; lead pictures report how far the lead is.
            progress(Progress {
                frames: index.pts.len(),
                output_bytes: std::fs::metadata(video_path)?.len(),
                source_time: reached,
            });
        }
        let past = reached >= keep_until;
        waiting = (!past).then_some(first);
        if past {
            break;
        }
        first = match decoder.next_observed_frame(cancel).map_err(media_error)? {
            Some(frame) => frame,
            None => {
                // The last picture is shown until the end.
                if let Some(last) = waiting.take() {
                    let shown = last.pts;
                    store(&mut writer, &mut index, &limits, video_path, last)?;
                    progress(Progress {
                        frames: index.pts.len(),
                        output_bytes: std::fs::metadata(video_path)?.len(),
                        source_time: shown,
                    });
                }
                break;
            }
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

/// Appends one derived picture to the stored video and its index.
fn store(
    writer: &mut MediaWriter,
    index: &mut ProxyIndex,
    limits: &Limits,
    video_path: &Path,
    picture: crate::VideoFrame,
) -> Result<()> {
    if index.pts.len() == limits.max_frames {
        return Err(ProxyError::FrameLimit);
    }
    index
        .pts
        .try_reserve(1)
        .map_err(|_| ProxyError::Allocation)?;
    index.alpha |= picture
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[3] != 255);
    // Shrinking has already happened in premultiplied space; the pixels were
    // unpremultiplied before. Store straight RGBA so every normal preview decoder
    // premultiplies exactly once.
    writer.write_video(&picture.rgba, picture.width, picture.height)?;
    index.pts.push(picture.pts);
    if std::fs::metadata(video_path)?.len() > limits.max_output_bytes {
        return Err(ProxyError::ByteLimit);
    }
    Ok(())
}

fn media_error(error: crate::MediaError) -> ProxyError {
    match error {
        crate::MediaError::Cancelled => ProxyError::Cancelled,
        error => ProxyError::Media(error),
    }
}

#[cfg(test)]
mod late_tests;
