//! Decoded microphone continuity, independent of the packet endpoint checks.

use std::path::Path;

use ct_model::Time;

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

pub(super) fn check_microphone(
    path: &Path,
    stream_index: usize,
    duration: f64,
) -> Result<(), String> {
    let mut decoder = ct_media::AudioDecoder::open(path, Some(stream_index), RATE, CHANNELS)
        .map_err(|error| format!("Microphone decoder: {error}"))?;
    // Matroska rounds each packet timestamp independently to milliseconds. Add
    // one output sample for resampling quantization; this does not borrow the
    // much wider recording-stop tolerance for gaps inside the audio stream.
    let tolerance = Time::from_millis(1) + Time::from_samples(1, RATE);
    // The recorded duration is already bounded by the caller. Permit the same
    // end-alignment allowance plus AAC priming and a padded final 1024-sample
    // frame. This is an allocation/work bound, not an exact sample-count test.
    let maximum_frames =
        ((duration + super::END_LIMIT) * f64::from(RATE)).ceil() as usize + 2 * 1_024;
    let maximum_chunks = (duration * 240.0).ceil() as usize + 32;
    let mut previous_end = None;
    let mut total_frames = 0_usize;
    let mut chunks = 0;
    while let Some(chunk) = decoder
        .next_chunk()
        .map_err(|error| format!("Microphone decoder: {error}"))?
    {
        chunks += 1;
        if chunks > maximum_chunks {
            return Err("Microphone decode exceeded the bounded chunk budget".into());
        }
        if chunk.samples.is_empty() || !chunk.samples.len().is_multiple_of(usize::from(CHANNELS)) {
            return Err("Microphone decoder returned an incomplete sample frame".into());
        }
        let frames = chunk.frames(CHANNELS);
        total_frames = total_frames
            .checked_add(frames)
            .ok_or("Microphone decoded sample count overflowed")?;
        if total_frames > maximum_frames {
            return Err("Microphone decode exceeded the bounded frame budget".into());
        }
        if chunk.samples.iter().any(|sample| !sample.is_finite()) {
            return Err("Microphone decoded a non-finite PCM sample".into());
        }
        if let Some(end) = previous_end {
            let difference = chunk.pts - end;
            if difference > tolerance {
                return Err(format!(
                    "Microphone decoded gap is {:.6} s",
                    difference.as_seconds()
                ));
            }
            if difference < -tolerance {
                return Err(format!(
                    "Microphone decoded overlap is {:.6} s",
                    (-difference).as_seconds()
                ));
            }
        }
        // AudioDecoder normalizes its stream origin. Raw packet PTS in the
        // parent oracle therefore still establish common-clock start alignment.
        previous_end = Some(chunk.pts + Time::from_samples(frames as i64, RATE));
    }
    if total_frames == 0 {
        return Err("Microphone has no decoded PCM samples".into());
    }
    // Silence is valid input; this oracle deliberately has no audible threshold.
    Ok(())
}
