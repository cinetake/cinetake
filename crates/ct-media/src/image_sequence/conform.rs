use super::{MAX_FRAMES, Result, SequenceError, SequencePlan};
use crate::{
    Container, EncoderPass, MediaWriter, MuxOptions, RateControl, VideoDecoder, VideoSettings,
    WriterOptions,
};
use ct_model::{FrameRate, MediaInfo};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Writes into a caller-owned staging file. The caller must remove partial output
/// on error and publish without replacing existing files only after success.
pub fn conform(
    plan: &SequencePlan,
    fps: FrameRate,
    staging: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<MediaInfo> {
    if fps.num == 0
        || fps.den == 0
        || fps.num > i32::MAX as u32
        || fps.den > i32::MAX as u32
        || !(1.0..=240.0).contains(&fps.as_f64())
    {
        return Err(SequenceError::FrameRate);
    }
    if plan.frames.is_empty() || plan.frames.len() > MAX_FRAMES {
        return Err(SequenceError::Count);
    }
    check_cancel(cancel)?;
    if let Ok(target) = staging.canonicalize() {
        for source in &plan.frames {
            if source.canonicalize()? == target {
                return Err(crate::MediaError::Unsupported(
                    "sequence output refers to an original image".into(),
                )
                .into());
            }
        }
    }
    let mut writer: Option<MediaWriter> = None;
    let mut dimensions = None;
    let mut orientation = None;
    for (index, path) in plan.frames.iter().enumerate() {
        check_cancel(cancel)?;
        let mut decoder = VideoDecoder::open(path, None)?;
        let frame = decoder
            .next_frame()?
            .ok_or_else(|| SequenceError::NotImage(path.clone()))?;
        let info = crate::probe(path)?;
        if decoder.next_frame()?.is_some() || !info.audio.is_empty() {
            return Err(SequenceError::NotImage(path.clone()));
        }
        // The copy carries no per-frame orientation: bake the display rotation
        // (e.g. EXIF of portrait photos) into the pixels. The first picture's
        // rotation applies to all: one stray tag (an orientation sensor flipping
        // during a time-lapse) must not fail a sequence of equally coded pictures.
        let rotation = *orientation
            .get_or_insert_with(|| info.video.first().map_or(0, |video| video.rotation));
        let frame =
            crate::thumbnail_strip::rotate(frame, crate::thumbnail_strip::quarter_turn(rotation));
        let size = [frame.width, frame.height];
        if dimensions.is_some_and(|previous| previous != size) {
            return Err(SequenceError::Dimensions(path.clone()));
        }
        if writer.is_none() {
            dimensions = Some(size);
            writer = Some(MediaWriter::create_with_options(
                staging,
                Some(&VideoSettings {
                    encoder: "ffv1".into(),
                    width: size[0],
                    height: size[1],
                    frame_rate: fps,
                    rate: RateControl::Quality(0),
                    keyframe_interval: Some(fps.nominal_fps()),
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
                    pass: EncoderPass::Single,
                    preserve_alpha: true,
                    movie_timescale: None,
                    metadata: Vec::new(),
                },
            )?);
        }
        writer
            .as_mut()
            .unwrap()
            .write_video(&frame.rgba, size[0], size[1])?;
        progress(index as u64 + 1, plan.frames.len() as u64);
    }
    check_cancel(cancel)?;
    writer.unwrap().finish()?;
    check_cancel(cancel)?;
    let mut info = crate::probe(staging)?;
    // Matroska rounds its container duration to milliseconds. Keep the exact source
    // clock in project metadata, matching the chosen rational frame rate.
    info.duration = fps.time_of_frame(plan.frames.len() as i64);
    info.video[0].frame_rate = Some(fps);
    Ok(info)
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(SequenceError::Cancelled)
    } else {
        Ok(())
    }
}
