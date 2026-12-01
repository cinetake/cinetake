//! Conversions between FFmpeg timestamps and project time.

use ct_model::Time;
use ffmpeg_next::Rational;
use ffmpeg_next::ffi::AV_NOPTS_VALUE;
use ffmpeg_next::format::context::Input;
use ffmpeg_next::format::stream::{Disposition, Stream};
use ffmpeg_next::media::Type;

/// FFmpeg's internal time base (microseconds), used by container-level values.
pub const AV_TIME_BASE: i64 = 1_000_000;

pub fn ts_to_time(ts: i64, tb: Rational) -> Time {
    Time::from_rational(ts, tb.numerator() as i64, tb.denominator() as i64)
}

/// Stream start timestamp, or 0 when the container does not declare one.
pub fn start_ts(start_time: i64) -> i64 {
    if start_time == AV_NOPTS_VALUE {
        0
    } else {
        start_time
    }
}

pub fn is_valid_ts(ts: i64) -> bool {
    ts != AV_NOPTS_VALUE
}

/// Declared start of a stream in project time, when it is valid and representable.
fn declared_start(stream: &Stream<'_>) -> Option<Time> {
    let (start, base) = (stream.start_time(), stream.time_base());
    if !is_valid_ts(start) || base.numerator() <= 0 || base.denominator() <= 0 {
        return None;
    }
    Time::checked_from_rational(
        start,
        i64::from(base.numerator()),
        i64::from(base.denominator()),
    )
}

/// The earliest declared start among a file's audio and video streams: the zero of
/// the container-level duration. Decoders keep their selected stream's own clock
/// (see `docs/caption-generation-setup.md`); only the duration scan uses this.
pub(crate) fn presentation_origin(input: &Input) -> Option<Time> {
    input
        .streams()
        .filter(|stream| {
            matches!(stream.parameters().medium(), Type::Audio | Type::Video)
                && !stream.disposition().contains(Disposition::ATTACHED_PIC)
        })
        .filter_map(|stream| declared_start(&stream))
        .min()
}

/// Seeks by the selected stream's timestamps and index. A default-stream seek can
/// skip the packet needed by another audio track or a sparse camera picture.
pub(crate) fn seek_stream(
    input: &mut ffmpeg_next::format::context::Input,
    index: usize,
    time_base: Rational,
    start: i64,
    time: Time,
) -> Result<(), ffmpeg_next::Error> {
    if time_base.numerator() <= 0 || time_base.denominator() <= 0 {
        return Err(ffmpeg_next::Error::InvalidData);
    }
    // A seek promises the preceding packet. Nearest-unit conversion can cross a
    // keyframe/packet boundary on coarse container clocks (e.g. 63.979ms -> 64ms).
    // Floor before adding the stream origin, including for negative positions.
    let units = (i128::from(time.ticks()) * i128::from(time_base.denominator())).div_euclid(
        i128::from(time_base.numerator()) * i128::from(ct_model::time::TICKS_PER_SECOND),
    );
    let target =
        (units + i128::from(start)).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    let seek = |input: &mut ffmpeg_next::format::context::Input, maximum| {
        // SAFETY: the caller exclusively owns this live input and validated the
        // selected stream index and its time base when opening its decoder.
        let result = unsafe {
            ffmpeg_next::ffi::avformat_seek_file(
                input.as_mut_ptr(),
                index as i32,
                i64::MIN,
                target,
                maximum,
                0,
            )
        };
        if result < 0 {
            Err(ffmpeg_next::Error::from(result))
        } else {
            Ok(())
        }
    };
    if let Err(error) = seek(input, target) {
        // Preserve support for formats that cannot seek backwards with a max bound.
        log::debug!("bounded seek failed ({error}), retrying unbounded");
        seek(input, i64::MAX)?;
    }
    Ok(())
}
