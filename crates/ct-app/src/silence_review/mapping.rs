use super::*;

/// Map half-open source bounds through the clip's positive-speed inverse.
/// Keep all arithmetic checked before constructing model Time values.
pub(super) fn timeline_range(clip: &Clip, source: &Range<Time>) -> Option<Range<Time>> {
    let speed = i128::from(clip.speed.ppm());
    if speed == 0 || clip.duration.ticks() <= 0 {
        return None;
    }
    let origin = i128::from(clip.source_in.ticks());
    let end = origin.checked_add(i128::from(clip.duration.ticks()) * speed / 1_000_000)?;
    let a = i128::from(source.start.ticks()).max(origin);
    let b = i128::from(source.end.ticks()).min(end);
    if a >= b {
        return None;
    }
    let map = |value: i128| {
        let offset = ((value - origin) * 1_000_000 + speed - 1) / speed;
        let value = i128::from(clip.start.ticks()) + offset;
        i64::try_from(value).ok().map(Time::from_ticks)
    };
    let range = map(a)?..map(b)?;
    (range.start < range.end).then_some(range)
}
