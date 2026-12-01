//! Clip speed on the timeline: speed and pitch badges, the hatching of freeze frames,
//! the media-end tick and drag labels, and the math of speed and hold drags.

use ct_model::{Clip, Edge, FrameRate, Speed, Time};
use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, pos2, vec2};
use egui_phosphor::regular as icon;

/// How far (in points) a dragged edge sticks at the media's edge before it holds the
/// frame there: a hold is never made by accident.
pub(super) const DETENT_PX: f32 = 16.0;

/// Speed drags snap to one of [`Speed::STEPS`] within this fraction of it.
const SNAP_FRACTION: f64 = 0.03;

/// Space a clip keeps free next to its badges (for its name).
const BADGE_ROOM: f32 = 24.0;

pub(super) mod colors {
    use egui::Color32;
    /// Badges of clips that play faster.
    pub const FASTER: Color32 = Color32::from_rgb(0xF5, 0xB0, 0x2E);
    /// Badges of clips that play slower.
    pub const SLOWER: Color32 = Color32::from_rgb(0x5C, 0xC8, 0xF2);
    /// Freeze frames and the media-end tick.
    pub const ICE: Color32 = Color32::from_rgb(0xC4, 0xEC, 0xFF);
}

/// Where a plain edge drag puts the edge, given where the media begins or ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Reach {
    /// Within the media: a trim to this time.
    Trim(Time),
    /// Just beyond it: the edge sticks at the media's edge.
    Detent(Time),
    /// Further: the frame at the media's edge is held up to this time.
    Hold(Time),
}

impl Reach {
    /// The time to drag the edge to.
    pub(super) fn time(self) -> Time {
        match self {
            Reach::Trim(t) | Reach::Detent(t) | Reach::Hold(t) => t,
        }
    }
}

/// Where the `edge` dragged to `t` goes when the media begins or ends at `media`
/// (`None`: no limit) and the detent is `detent` long.
pub(super) fn reach(edge: Edge, t: Time, media: Option<Time>, detent: Time) -> Reach {
    let Some(media) = media else {
        return Reach::Trim(t);
    };
    let beyond = match edge {
        Edge::Start => media - t,
        Edge::End => t - media,
    };
    if beyond <= Time::ZERO {
        Reach::Trim(t)
    } else if beyond <= detent {
        Reach::Detent(media)
    } else {
        Reach::Hold(t)
    }
}

/// The step of [`Speed::STEPS`] within 3 % of `factor`, if any.
pub(super) fn snapped_step(factor: f64) -> Option<Speed> {
    Speed::STEPS
        .into_iter()
        .find(|step| (factor / step.factor() - 1.0).abs() <= SNAP_FRACTION)
}

/// Where a speed drag puts the `edge` for pointer time `t`: the clip then plays its
/// media `span` between the edge and `anchor`, the edge that stays. With `snap` a
/// speed within 3 % of a step becomes that step exactly; otherwise the edge goes to
/// the nearest frame.
pub(super) fn retime_target(
    span: Time,
    edge: Edge,
    anchor: Time,
    t: Time,
    rate: FrameRate,
    snap: bool,
) -> Time {
    let length = match edge {
        Edge::Start => anchor - t,
        Edge::End => t - anchor,
    };
    if snap
        && length > Time::ZERO
        && let Some(step) = snapped_step(span.ticks() as f64 / length.ticks() as f64)
        && let Some(length) = step.timeline_len(span)
    {
        return match edge {
            Edge::Start => anchor - length,
            Edge::End => anchor + length,
        };
    }
    rate.snap_nearest(t)
}

/// Ice-tinted diagonal hatching over a freeze frame.
pub(super) fn draw_still(painter: &Painter, rect: Rect) {
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let stroke = Stroke::new(1.5, colors::ICE.gamma_multiply(0.35));
    let mut x = rect.left() - rect.height();
    while x < rect.right() {
        painter.line_segment(
            [pos2(x, rect.bottom()), pos2(x + rect.height(), rect.top())],
            stroke,
        );
        x += 9.0;
    }
}

/// A pill with `text` ending at `right` (its top right corner), if it stays right of
/// `left`.
fn badge(painter: &Painter, right: Pos2, text: String, fill: Color32, left: f32) -> Option<Rect> {
    let galley = painter.layout_no_wrap(text, FontId::proportional(10.0), Color32::BLACK);
    let size = galley.size() + vec2(8.0, 2.0);
    let rect = Rect::from_min_size(pos2(right.x - size.x, right.y), size);
    if rect.left() < left {
        return None;
    }
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    painter.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        Color32::from_rgb(0x1A, 0x1A, 0x1A),
    );
    Some(rect)
}

/// Badges at the top right of a clip: its speed (amber when faster, sky blue when
/// slower) and its pitch shift, each only when it fits. Returns the speed badge's
/// rectangle (it opens the speed menu).
pub(super) fn draw_badges(painter: &Painter, inner: Rect, clip: &Clip) -> Option<Rect> {
    let left = inner.left() + BADGE_ROOM;
    // Clear of the fade handle in the corner of clips with sound.
    let margin = if clip.source.has_audio() { 12.0 } else { 3.0 };
    let mut right = pos2(inner.right() - margin, inner.top() + 1.0);
    let mut speed_badge = None;
    if !clip.speed.is_normal() && !clip.is_still() {
        let fill = if clip.speed > Speed::NORMAL {
            colors::FASTER
        } else {
            colors::SLOWER
        };
        let text = format!("{} {}", icon::GAUGE, clip.speed.label());
        // Without room for the speed there is none for the pitch either.
        let rect = badge(painter, right, text, fill, left)?;
        right.x = rect.left() - 3.0;
        speed_badge = Some(rect);
    }
    if clip.audio.pitch != 0.0 && clip.source.has_audio() {
        let text = format!(
            "{} {}",
            icon::MUSIC_NOTE,
            crate::ui::speed::semitones(clip.audio.pitch)
        );
        badge(painter, right, text, colors::ICE, left);
    }
    speed_badge
}

/// The thin tick where a dragged clip's media begins or ends, labelled.
pub(super) fn draw_media_tick(painter: &Painter, x: f32, row: Rect, label: &str) {
    let stroke = Stroke::new(1.5, colors::ICE);
    painter.vline(x, row.top()..=row.bottom(), stroke);
    painter.text(
        pos2(x + 3.0, row.top() + 2.0),
        Align2::LEFT_TOP,
        label,
        FontId::proportional(9.5),
        colors::ICE,
    );
}

/// A small label near the pointer during a drag (the speed, a hint).
pub(super) fn draw_drag_label(painter: &Painter, at: Pos2, text: &str) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), Color32::WHITE);
    let rect = Rect::from_min_size(
        at + vec2(12.0, -galley.size().y - 14.0),
        galley.size() + vec2(10.0, 4.0),
    );
    painter.rect_filled(rect, CornerRadius::same(4), Color32::from_black_alpha(220));
    painter.galley(rect.min + vec2(5.0, 2.0), galley, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(seconds: f64) -> Time {
        Time::from_seconds(seconds)
    }

    #[test]
    fn edges_stick_at_the_media_before_they_hold() {
        let detent = s(0.4);
        let end = Some(s(10.0));
        assert_eq!(reach(Edge::End, s(9.0), end, detent), Reach::Trim(s(9.0)));
        assert_eq!(reach(Edge::End, s(10.0), end, detent), Reach::Trim(s(10.0)));
        assert_eq!(
            reach(Edge::End, s(10.3), end, detent),
            Reach::Detent(s(10.0))
        );
        assert_eq!(
            reach(Edge::End, s(10.4), end, detent),
            Reach::Detent(s(10.0))
        );
        assert_eq!(reach(Edge::End, s(10.5), end, detent), Reach::Hold(s(10.5)));
        let start = Some(s(2.0));
        assert_eq!(
            reach(Edge::Start, s(3.0), start, detent),
            Reach::Trim(s(3.0))
        );
        assert_eq!(
            reach(Edge::Start, s(1.8), start, detent),
            Reach::Detent(s(2.0))
        );
        assert_eq!(
            reach(Edge::Start, s(1.0), start, detent),
            Reach::Hold(s(1.0))
        );
        // Without a media limit (pictures, stills) a drag is a trim.
        assert_eq!(
            reach(Edge::End, s(99.0), None, detent),
            Reach::Trim(s(99.0))
        );
        assert_eq!(Reach::Detent(s(2.0)).time(), s(2.0));
    }

    #[test]
    fn speeds_snap_to_steps_within_three_percent() {
        assert_eq!(snapped_step(2.05), Some(Speed::from_factor(2.0)));
        assert_eq!(snapped_step(1.95), Some(Speed::from_factor(2.0)));
        assert_eq!(snapped_step(0.51), Some(Speed::from_factor(0.5)));
        assert_eq!(snapped_step(9.8), Some(Speed::MAX));
        assert_eq!(snapped_step(2.2), None);
        assert_eq!(snapped_step(1.12), None, "between 1× and 1.25×");
    }

    #[test]
    fn speed_drags_land_on_steps_or_frames() {
        let rate = FrameRate::FPS_30;
        let span = s(6.0);
        // The end dragged to 2.95 s after the start: about 2.03×, which snaps to 2×.
        let t = retime_target(span, Edge::End, s(1.0), s(3.95), rate, true);
        assert_eq!(t, s(4.0));
        // Without snapping the edge goes to the nearest frame.
        let t = retime_target(span, Edge::End, s(1.0), s(3.94) + Time(10), rate, false);
        assert_eq!(t, rate.time_of_frame(118));
        // Far from a step: the nearest frame, too.
        let t = retime_target(span, Edge::End, s(1.0), s(3.5), rate, true);
        assert_eq!(t, s(3.5));
        // The start edge: the end stays, 6 s of media in 1.5 s is 4×.
        let t = retime_target(span, Edge::Start, s(10.0), s(8.48), rate, true);
        assert_eq!(t, s(8.5));
        // Before the anchor nothing snaps.
        let t = retime_target(span, Edge::End, s(1.0), s(0.5), rate, true);
        assert_eq!(t, s(0.5));
    }
}
