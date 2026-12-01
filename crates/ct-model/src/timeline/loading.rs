//! Checked admission for persisted clip clocks, before transition scans.
//! General editing/query Time arithmetic is deliberately unchanged.
use super::{Clip, MIN_CLIP_DURATION, Time, Track};

const PPM: i128 = 1_000_000;

fn time(value: i128) -> Result<Time, String> {
    i64::try_from(value)
        .map(Time)
        .map_err(|_| "clip clock exceeds the supported time range".to_owned())
}

/// Existing source-fitting policy, with wide intermediates and no wrapped capacity.
/// Called after speed eligibility normalization. Only the chosen output is narrowed.
pub(super) fn fit_source(clip: &mut Clip) -> Result<(), String> {
    let Some(len) = clip.source_len else {
        return Ok(());
    };
    if clip.is_still() {
        return Ok(());
    }
    let len = i128::from(len.ticks());
    let span = clip.speed.source_len_wide(clip.duration);
    if i128::from(clip.source_in.ticks()) + span > len {
        let capacity = |source_in: Time| {
            ((len - i128::from(source_in.ticks()) + 1) * PPM - 1)
                .div_euclid(i128::from(clip.speed.ppm()))
        };
        let minimum = i128::from(MIN_CLIP_DURATION.ticks());
        if capacity(clip.source_in) < minimum {
            clip.source_in = time((len - span).max(0))?;
        }
        clip.duration = time(
            i128::from(clip.duration.ticks())
                .min(capacity(clip.source_in))
                .max(minimum),
        )?;
    }
    Ok(())
}

/// Check each intermediate used by the existing end/source helpers, not just the
/// combined source end (a negative source-in could hide an oversized span).
pub(super) fn validate_clocks(clip: &Clip) -> Result<(), String> {
    time(i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()))?;
    let span = clip.speed.source_len_wide(clip.duration);
    time(span)?;
    time(i128::from(clip.source_in.ticks()) + span)?;
    Ok(())
}

/// Preserve the existing repair order: shortening and magnetic repositioning may
/// make an old owning end representable. No unchecked end is read until admission.
pub(super) fn finish_track(track: &mut Track, repaired: bool) -> Result<(), String> {
    if repaired {
        track.sort();
        if track.magnetic {
            let mut next = Time::ZERO;
            for clip in &mut track.clips {
                let end = time(i128::from(next.ticks()) + i128::from(clip.duration.ticks()))?;
                clip.start = next;
                next = end;
            }
        }
    }
    for clip in &track.clips {
        validate_clocks(clip)?;
    }
    track.fit_transitions();
    Ok(())
}
