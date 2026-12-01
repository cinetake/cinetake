//! Zoom & pan: the maths between a "view rectangle" on the canvas and a clip's scale
//! and position, plus automatic zoom suggestions from recorded clicks.

use serde::{Deserialize, Serialize};

use crate::animation::Animatable;
use crate::cursor::CursorTrack;
use crate::time::Time;
use crate::timeline::Transform;

/// Part of the canvas to show full screen: centre and width in canvas pixels (the
/// height follows from the canvas aspect ratio).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub center: [f32; 2],
    pub width: f32,
}

impl View {
    pub fn full(canvas: [u32; 2]) -> Self {
        Self {
            center: [canvas[0] as f32 / 2.0, canvas[1] as f32 / 2.0],
            width: canvas[0] as f32,
        }
    }

    pub fn zoom(&self, canvas: [u32; 2]) -> f32 {
        canvas[0] as f32 / self.width.max(1.0)
    }

    /// Height for the canvas aspect ratio.
    pub fn height(&self, canvas: [u32; 2]) -> f32 {
        self.width * canvas[1] as f32 / canvas[0].max(1) as f32
    }

    /// Keeps the view inside the canvas and no wider than it.
    pub fn clamped(mut self, canvas: [u32; 2]) -> Self {
        let (cw, ch) = (canvas[0] as f32, canvas[1] as f32);
        self.width = self.width.clamp(cw / 20.0, cw);
        let (hw, hh) = (self.width / 2.0, self.height(canvas) / 2.0);
        self.center[0] = self.center[0].clamp(hw, cw - hw);
        self.center[1] = self.center[1].clamp(hh, ch - hh);
        self
    }
}

/// Unzoomed scale and position of a clip (it shows the full canvas). A clip keeps it on
/// its transform while a zoom & pan animation drives its scale and position.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZoomRest {
    pub scale: f32,
    /// Offset of the clip's centre from the canvas centre, in canvas pixels.
    pub position: [f32; 2],
}

/// Scale and position (offset from the canvas centre) that show `view` of a clip
/// whose unzoomed transform is `rest`.
pub fn transform_for_view(view: View, canvas: [u32; 2], rest: ZoomRest) -> (f32, [f32; 2]) {
    let k = view.zoom(canvas);
    let c = [canvas[0] as f32 / 2.0, canvas[1] as f32 / 2.0];
    (
        rest.scale * k,
        [
            (c[0] + rest.position[0] - view.center[0]) * k,
            (c[1] + rest.position[1] - view.center[1]) * k,
        ],
    )
}

/// The view that a clip's current `scale` / `position` shows, relative to its rest
/// transform (inverse of [`transform_for_view`]).
pub fn view_for_transform(
    canvas: [u32; 2],
    rest: ZoomRest,
    scale: f32,
    position: [f32; 2],
) -> View {
    let k = (scale / rest.scale.max(1e-6)).max(1e-3);
    let c = [canvas[0] as f32 / 2.0, canvas[1] as f32 / 2.0];
    View {
        center: [
            c[0] + rest.position[0] - position[0] / k,
            c[1] + rest.position[1] - position[1] / k,
        ],
        width: canvas[0] as f32 / k,
    }
}

/// Unzoomed scale and position of a clip at clip time `t`. While its scale or position
/// is animated, that property rests where it was when the zoom & pan animation was
/// created, however its keyframes are edited later. Otherwise (no zoom, or an
/// animation made elsewhere) the clip rests as it is at `t`.
pub fn rest_transform(transform: &Transform, t: Time) -> ZoomRest {
    let stored = transform.zoom_rest;
    ZoomRest {
        scale: match stored {
            Some(rest) if transform.scale.is_animated() => rest.scale,
            _ => transform.scale.at(t),
        },
        position: match stored {
            Some(rest) if transform.position.is_animated() => rest.position,
            _ => transform.position.at(t),
        },
    }
}

/// Replaces the scale and position animation of `transform` with zoom `keys` (clip
/// time, view) relative to `rest`, which is stored with them; without keys the clip
/// rests unzoomed and no rest is stored.
pub fn set_zoom_keyframes(
    transform: &mut Transform,
    canvas: [u32; 2],
    rest: ZoomRest,
    keys: &[(Time, View)],
) {
    transform.scale = Animatable::constant(rest.scale);
    transform.position = Animatable::constant(rest.position);
    transform.zoom_rest = (!keys.is_empty()).then_some(rest);
    for &(t, view) in keys {
        let (scale, position) = transform_for_view(view, canvas, rest);
        transform.scale.set_at(t, scale, true);
        transform.position.set_at(t, position, true);
    }
}

/// Keeps the stored rest in step after keyframes of `transform` were added or removed
/// outside the zoom drawer: a property without keyframes rests at its constant value
/// (and keeps resting there once it gets keyframes again); with neither scale nor
/// position animated no zoom is left.
pub fn sync_zoom_rest(transform: &mut Transform) {
    let scale_animated = transform.scale.is_animated();
    let position_animated = transform.position.is_animated();
    if !scale_animated && !position_animated {
        transform.zoom_rest = None;
    } else if let Some(rest) = &mut transform.zoom_rest {
        if !scale_animated {
            rest.scale = transform.scale.value;
        }
        if !position_animated {
            rest.position = transform.position.value;
        }
    }
}

/// One zoom of an automatic zoom animation: hold `view` from `start` to `end` (clip
/// time).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomSpan {
    pub start: Time,
    pub end: Time,
    pub view: View,
}

/// Keyframes (clip time, view) that zoom in on each of `spans` (in order, not
/// overlapping, as from [`suggest_zooms`]): from the full canvas within `ramp` before
/// its start, holding its view until its end and back out within `ramp`. Spans too
/// close to zoom out and back in between them pan from one view to the next instead.
/// Times lie inside the clip (`0..duration`) and strictly increase, so no key replaces
/// another.
pub fn zoom_keyframes(
    spans: &[ZoomSpan],
    canvas: [u32; 2],
    ramp: Time,
    duration: Time,
) -> Vec<(Time, View)> {
    let full = View::full(canvas);
    let last = duration - Time(1);
    let mut keys: Vec<(Time, View)> = Vec::new();
    // Keys that would not come after the previous one are dropped.
    let mut push = |t: Time, view: View| {
        let t = t.clamp(Time::ZERO, last.max(Time::ZERO));
        if keys.last().is_none_or(|(prev, _)| t > *prev) {
            keys.push((t, view));
        }
    };
    // When the previous zoom pans into this one: the time its view is reached.
    let mut arrival: Option<Time> = None;
    for (i, span) in spans.iter().enumerate() {
        let reached = arrival.unwrap_or_else(|| {
            // Zoom in, unless the clip starts with this view.
            if span.start > Time::ZERO {
                push((span.start - ramp).max(Time::ZERO), full);
            }
            span.start
        });
        push(reached, span.view);
        push(span.end, span.view);
        arrival = spans.get(i + 1).and_then(|next| {
            // No room to zoom out and back in: pan straight on from the end of the hold.
            // The pan takes `ramp`, stretched to fill the gap, but reaches the next view
            // by its first click (`LEAD` after its start).
            (next.start - span.end <= ramp + ramp).then(|| {
                (span.end + ramp)
                    .clamp(next.start, next.start + LEAD)
                    .min(next.end)
            })
        });
        if arrival.is_none() {
            push(span.end + ramp, full);
        }
    }
    keys
}

/// A suggested zoom: hold a view around `center` (recorded pixels) from `start` to
/// `end` (recording time).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomSuggestion {
    pub start: Time,
    pub end: Time,
    pub center: [f32; 2],
}

/// Clicks further apart than this start a new zoom.
const CLUSTER_GAP: Time = Time::from_millis(2_500);
/// The zoom is reached this long before the first click…
const LEAD: Time = Time::from_millis(700);
/// …and held this long after the last one.
const HOLD: Time = Time::from_millis(1_200);

/// Groups the clicks in `[from, to)` into zooms: clicks close in time and space share
/// one view centred on them.
pub fn suggest_zooms(track: &CursorTrack, from: Time, to: Time) -> Vec<ZoomSuggestion> {
    let far = track.size[0].max(track.size[1]) as f32 * 0.3;
    let mut groups: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut spans: Vec<(Time, Time)> = Vec::new();
    for click in track
        .clicks
        .iter()
        .filter(|c| c.down && c.t >= from && c.t < to)
    {
        let p = [click.x, click.y];
        let joins = spans
            .last()
            .is_some_and(|(_, last)| click.t - *last <= CLUSTER_GAP)
            && groups.last().is_some_and(|g| {
                let c = centroid(g);
                (c[0] - p[0]).hypot(c[1] - p[1]) <= far
            });
        if joins {
            groups.last_mut().expect("joined a group").push(p);
            spans.last_mut().expect("joined a span").1 = click.t;
        } else {
            groups.push(vec![p]);
            spans.push((click.t, click.t));
        }
    }
    let mut zooms: Vec<ZoomSuggestion> = Vec::new();
    for (group, (first, last)) in groups.iter().zip(spans) {
        let zoom = ZoomSuggestion {
            start: (first - LEAD).max(from),
            end: (last + HOLD).min(to),
            center: centroid(group),
        };
        // Overlapping zooms (close in time, apart in space) pan instead of zooming out.
        if let Some(prev) = zooms.last_mut()
            && zoom.start <= prev.end
        {
            prev.end = zoom.start;
        }
        zooms.push(zoom);
    }
    zooms
}

fn centroid(points: &[[f32; 2]]) -> [f32; 2] {
    let n = points.len().max(1) as f32;
    let sum = points
        .iter()
        .fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]]);
    [sum[0] / n, sum[1] / n]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cursor::{Click, MouseButton};

    const CANVAS: [u32; 2] = [1920, 1080];

    /// A clip that fits the canvas, unzoomed.
    const FIT: ZoomRest = ZoomRest {
        scale: 1.0,
        position: [0.0, 0.0],
    };

    /// A clip at half size, off centre.
    const SMALL: ZoomRest = ZoomRest {
        scale: 0.5,
        position: [100.0, -50.0],
    };

    /// Shows the top right part of the canvas at 2×.
    const ZOOMED: View = View {
        center: [1400.0, 300.0],
        width: 960.0,
    };

    #[test]
    fn views_and_transforms_are_inverse() {
        let (scale, position) = transform_for_view(ZOOMED, CANVAS, FIT);
        assert_eq!(scale, 2.0);
        // The point (1400, 300) moves to the canvas centre.
        assert_eq!(position, [(960.0 - 1400.0) * 2.0, (540.0 - 300.0) * 2.0]);
        let back = view_for_transform(CANVAS, FIT, scale, position);
        assert_eq!(back, ZOOMED);
        assert_eq!(
            view_for_transform(CANVAS, SMALL, SMALL.scale, SMALL.position),
            View::full(CANVAS)
        );
    }

    #[test]
    fn views_stay_inside_the_canvas() {
        let v = View {
            center: [10.0, 1070.0],
            width: 960.0,
        }
        .clamped(CANVAS);
        assert_eq!(v.center, [480.0, 810.0]);
        assert_eq!(
            View {
                center: [0.0, 0.0],
                width: 5000.0
            }
            .clamped(CANVAS),
            View::full(CANVAS)
        );
    }

    fn click(ms: i64, x: f32, y: f32) -> Click {
        Click {
            t: Time::from_millis(ms),
            x,
            y,
            button: MouseButton::Left,
            down: true,
        }
    }

    #[test]
    fn clicks_are_grouped_into_zooms() {
        let mut track = CursorTrack {
            size: [1920, 1080],
            ..Default::default()
        };
        track.clicks = vec![
            click(2_000, 100.0, 100.0),
            click(3_000, 140.0, 120.0),
            // Long pause: a new zoom elsewhere.
            click(9_000, 1500.0, 900.0),
            // Soon after but far away: pans instead of zooming out in between.
            click(10_000, 300.0, 900.0),
        ];
        let zooms = suggest_zooms(&track, Time::ZERO, Time::from_seconds(20.0));
        assert_eq!(zooms.len(), 3);
        assert_eq!(zooms[0].center, [120.0, 110.0]);
        assert_eq!(zooms[0].start, Time::from_millis(1_300));
        assert_eq!(zooms[0].end, Time::from_millis(4_200));
        assert_eq!(zooms[1].end, zooms[2].start, "back-to-back zooms pan");
        // Clicks outside the clip's source range are ignored.
        assert_eq!(
            suggest_zooms(&track, Time::from_seconds(8.5), Time::from_seconds(20.0)).len(),
            2
        );
    }

    const RAMP: Time = Time::from_millis(600);

    fn recording(clicks: Vec<Click>) -> CursorTrack {
        CursorTrack {
            size: [1920, 1080],
            clicks,
            ..Default::default()
        }
    }

    /// Zooms on the clicks of a clip that shows `[from, to)` of the recording (1:1 on
    /// the canvas), and their keyframes.
    fn auto_zoom(track: &CursorTrack, from: Time, to: Time) -> (Vec<ZoomSpan>, Vec<(Time, View)>) {
        let spans: Vec<ZoomSpan> = suggest_zooms(track, from, to)
            .iter()
            .map(|z| ZoomSpan {
                start: z.start - from,
                end: z.end - from,
                view: View {
                    center: z.center,
                    width: 960.0,
                }
                .clamped(CANVAS),
            })
            .collect();
        let keys = zoom_keyframes(&spans, CANVAS, RAMP, to - from);
        (spans, keys)
    }

    fn animated(keys: &[(Time, View)]) -> Transform {
        let mut transform = Transform::default();
        set_zoom_keyframes(&mut transform, CANVAS, FIT, keys);
        transform
    }

    /// The view `transform` shows at `t`, as the zoom drawer frames it.
    fn shown(transform: &Transform, t: Time) -> View {
        view_for_transform(
            CANVAS,
            rest_transform(transform, t),
            transform.scale.at(t),
            transform.position.at(t),
        )
    }

    /// A transform resting at `rest`, without keyframes.
    fn resting(rest: ZoomRest) -> Transform {
        let mut transform = Transform::default();
        transform.scale.value = rest.scale;
        transform.position.value = rest.position;
        transform
    }

    fn assert_near(a: View, b: View, what: &str) {
        let d = (a.center[0] - b.center[0]).abs()
            + (a.center[1] - b.center[1]).abs()
            + (a.width - b.width).abs();
        assert!(d < 0.5, "{what}: {a:?} instead of {b:?}");
    }

    fn assert_inside_and_increasing(keys: &[(Time, View)], duration: Time) {
        assert!(
            keys.iter().all(|(t, _)| *t >= Time::ZERO && *t < duration),
            "keys inside the clip: {keys:?}"
        );
        assert!(
            keys.windows(2).all(|k| k[0].0 < k[1].0),
            "no key replaces another: {keys:?}"
        );
    }

    #[test]
    fn every_click_is_shown_zoomed_in() {
        // A second click far from the first one: the zooms pan into each other back to
        // back, pan across a short gap or zoom out and back in.
        let to = Time::from_seconds(20.0);
        for t2 in (2_700..=7_000).step_by(100) {
            let track = recording(vec![click(2_000, 100.0, 100.0), click(t2, 1500.0, 900.0)]);
            let (spans, keys) = auto_zoom(&track, Time::ZERO, to);
            assert_eq!(spans.len(), 2);
            assert_inside_and_increasing(&keys, to);
            let transform = animated(&keys);
            assert_near(
                shown(&transform, Time::from_millis(2_000)),
                spans[0].view,
                &format!("first click (second at {t2} ms)"),
            );
            assert_near(
                shown(&transform, Time::from_millis(t2)),
                spans[1].view,
                &format!("second click at {t2} ms"),
            );
        }
    }

    #[test]
    fn close_zooms_pan_without_zooming_out() {
        // 0.3 s between the zooms: [1.3, 3.2] and [3.5, 5.4].
        let to = Time::from_seconds(20.0);
        let track = recording(vec![
            click(2_000, 100.0, 100.0),
            click(4_200, 1500.0, 900.0),
        ]);
        let (spans, keys) = auto_zoom(&track, Time::ZERO, to);
        let full = View::full(CANVAS);
        let s = Time::from_millis;
        assert_eq!(
            keys,
            vec![
                (s(700), full),
                (s(1_300), spans[0].view),
                (s(3_200), spans[0].view),
                (s(3_800), spans[1].view),
                (s(5_400), spans[1].view),
                (s(6_000), full),
            ]
        );
        // Back to back zooms hold the first view to its end, then pan.
        let track = recording(vec![
            click(2_000, 100.0, 100.0),
            click(3_500, 1500.0, 900.0),
        ]);
        let (spans, keys) = auto_zoom(&track, Time::ZERO, to);
        assert_eq!(spans[0].end, spans[1].start);
        assert_eq!(
            keys,
            vec![
                (s(700), full),
                (s(1_300), spans[0].view),
                (s(2_800), spans[0].view),
                (s(3_400), spans[1].view),
                (s(4_700), spans[1].view),
                (s(5_300), full),
            ]
        );
    }

    #[test]
    fn a_zoom_at_the_clip_start_keeps_the_rest_transform() {
        // The clip starts 0.3 s before a click, so it starts zoomed in.
        let (from, to) = (Time::from_seconds(5.0), Time::from_seconds(10.0));
        let track = recording(vec![click(5_300, 1500.0, 900.0)]);
        let (spans, keys) = auto_zoom(&track, from, to);
        assert_eq!(keys[0], (Time::ZERO, spans[0].view));
        assert_inside_and_increasing(&keys, to - from);

        let mut transform = resting(SMALL);
        let rest = rest_transform(&transform, Time::ZERO);
        assert_eq!(rest, SMALL);
        set_zoom_keyframes(&mut transform, CANVAS, rest, &keys);
        assert_eq!(transform.zoom_rest, Some(SMALL));
        assert_eq!(rest_transform(&transform, Time::ZERO), SMALL);
        assert_near(shown(&transform, Time::ZERO), spans[0].view, "start");
        assert_near(
            shown(&transform, Time::from_seconds(4.0)),
            View::full(CANVAS),
            "after the zoom",
        );
        // Fit shows the clip at rest.
        assert_eq!(
            transform_for_view(View::full(CANVAS), CANVAS, SMALL),
            (SMALL.scale, SMALL.position)
        );
        // Zooming on the clicks again does not multiply the zoom.
        let rest = rest_transform(&transform, Time::ZERO);
        set_zoom_keyframes(&mut transform, CANVAS, rest, &keys);
        assert_eq!(transform.scale.at(Time::ZERO), 1.0);
        // Removing the zoom leaves the clip at rest.
        let rest = rest_transform(&transform, Time::ZERO);
        set_zoom_keyframes(&mut transform, CANVAS, rest, &[]);
        assert_eq!(transform, resting(SMALL));
    }

    #[test]
    fn edited_keyframes_keep_the_stored_rest() {
        let s = Time::from_seconds;
        let mut transform = resting(SMALL);
        let keys = [(s(1.0), View::full(CANVAS)), (s(2.0), ZOOMED)];
        set_zoom_keyframes(&mut transform, CANVAS, SMALL, &keys);
        // Like the properties panel or the canvas handles: keyframes change, the rest
        // stays.
        transform.scale.set_at(s(1.0), 0.25, false);
        transform.position.set_at(s(1.0), [0.0, 0.0], false);
        for t in [Time::ZERO, s(1.0), s(1.5), s(2.0), s(9.0)] {
            assert_eq!(rest_transform(&transform, t), SMALL, "at {t:?}");
        }
        assert_near(shown(&transform, s(2.0)), ZOOMED, "zoomed in");
        // Half the rest scale, at the canvas centre: the clip shows twice the canvas.
        assert_near(
            shown(&transform, s(1.0)),
            View {
                center: [960.0 + 100.0, 540.0 - 50.0],
                width: 3840.0,
            },
            "zoomed out",
        );
        // Removing the zoom returns to the rest.
        let rest = rest_transform(&transform, s(1.0));
        set_zoom_keyframes(&mut transform, CANVAS, rest, &[]);
        assert_eq!(transform, resting(SMALL));
    }

    #[test]
    fn a_clip_animated_elsewhere_rests_as_it_is() {
        let s = Time::from_seconds;
        // Like the properties panel: a scale keyframe at 0 s, set to 50 %. Its constant
        // value stays at 100 %.
        let mut transform = Transform::default();
        transform.scale.add_keyframe(Time::ZERO);
        transform.scale.set_at(Time::ZERO, 0.5, false);
        assert_eq!(transform.scale.value, 1.0);
        let half = ZoomRest {
            scale: 0.5,
            position: [0.0, 0.0],
        };
        assert_eq!(rest_transform(&transform, s(1.0)), half);
        assert_eq!(shown(&transform, s(1.0)), View::full(CANVAS), "unzoomed");
        // A zoom from there starts at the clip as it is.
        let rest = rest_transform(&transform, s(1.0));
        set_zoom_keyframes(&mut transform, CANVAS, rest, &[(s(2.0), ZOOMED)]);
        assert_eq!(transform.scale.at(s(2.0)), 1.0, "2× of 50 %");
        assert_eq!(rest_transform(&transform, s(2.0)), half);
        // Removing it keeps the clip at 50 %.
        let rest = rest_transform(&transform, s(2.0));
        set_zoom_keyframes(&mut transform, CANVAS, rest, &[]);
        assert_eq!(transform, resting(half));
        // Animations made elsewhere rest where the playhead is.
        transform.position.set_at(s(1.0), [0.0, 0.0], true);
        transform.position.set_at(s(3.0), [200.0, 0.0], true);
        assert_eq!(rest_transform(&transform, s(2.0)).position, [100.0, 0.0]);
        assert_eq!(shown(&transform, s(2.0)), View::full(CANVAS));
    }

    #[test]
    fn properties_without_keyframes_rest_at_their_value() {
        let s = Time::from_seconds;
        let mut transform = Transform::default();
        set_zoom_keyframes(
            &mut transform,
            CANVAS,
            FIT,
            &[(s(1.0), View::full(CANVAS)), (s(2.0), ZOOMED)],
        );
        // All position keyframes removed, then the clip moved.
        transform.position.remove_keyframe(s(1.0));
        transform.position.remove_keyframe(s(2.0));
        transform.position.set_at(s(2.0), [300.0, 0.0], false);
        let moved = ZoomRest {
            scale: 1.0,
            position: [300.0, 0.0],
        };
        assert_eq!(rest_transform(&transform, s(2.0)), moved);
        // Getting keyframes again (the properties panel syncs around its toggles), the
        // position keeps resting where it is.
        sync_zoom_rest(&mut transform);
        transform.position.add_keyframe(s(3.0));
        sync_zoom_rest(&mut transform);
        assert_eq!(transform.zoom_rest, Some(moved));
        assert_eq!(rest_transform(&transform, s(2.0)), moved);
        // Without scale and position keyframes no zoom is left.
        transform.scale.remove_keyframe(s(1.0));
        transform.scale.remove_keyframe(s(2.0));
        transform.position.remove_keyframe(s(3.0));
        sync_zoom_rest(&mut transform);
        assert_eq!(transform.zoom_rest, None);
        assert_eq!(
            rest_transform(&transform, s(2.0)),
            ZoomRest {
                scale: 2.0,
                position: [300.0, 0.0],
            }
        );
    }

    #[test]
    fn the_rest_is_saved_only_with_a_zoom() {
        let json = serde_json::to_value(Transform::default()).unwrap();
        assert!(json.get("zoom_rest").is_none(), "{json}");
        // Files written before the rest was stored still load.
        let old: Transform = serde_json::from_str(r#"{"scale":{"value":0.5}}"#).unwrap();
        assert_eq!(old, resting(ZoomRest { scale: 0.5, ..FIT }));
        let mut zoomed = Transform::default();
        set_zoom_keyframes(&mut zoomed, CANVAS, SMALL, &[(Time::ZERO, ZOOMED)]);
        let mut json = serde_json::to_value(&zoomed).unwrap();
        let back: Transform = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, zoomed);
        json.as_object_mut().unwrap().remove("zoom_rest");
        let old: Transform = serde_json::from_value(json).unwrap();
        assert_eq!(old.zoom_rest, None);
        assert_eq!(old.scale, zoomed.scale);
    }

    #[test]
    fn trimming_and_splitting_keep_the_zoom() {
        use crate::timeline::{Clip, ClipSource, Timeline};
        let s = Time::from_seconds;
        let mut clip = Clip::new(
            Time::ZERO,
            s(10.0),
            ClipSource::Color([0, 0, 0, 255]),
            Time::ZERO,
            None,
        );
        let keys = [
            (s(2.0), View::full(CANVAS)),
            (s(4.0), ZOOMED),
            (s(6.0), ZOOMED),
            (s(8.0), View::full(CANVAS)),
        ];
        set_zoom_keyframes(&mut clip.transform, CANVAS, SMALL, &keys);
        let mut timeline = Timeline::with_tracks(1);
        let id = timeline.insert_clip(0, clip).unwrap();
        // The view and the rest at timeline time `t`.
        let at = |timeline: &Timeline, t: Time| {
            let clip = timeline.tracks[0].clip_at(t).expect("clip");
            (
                shown(&clip.transform, t - clip.start),
                rest_transform(&clip.transform, t - clip.start),
            )
        };
        let times: Vec<Time> = (6..20).map(|i| Time::from_millis(i * 500)).collect();
        let before: Vec<_> = times.iter().map(|&t| at(&timeline, t)).collect();
        timeline.trim_start(id, s(2.5)).unwrap();
        timeline.split(&[id], s(5.0)).unwrap();
        for (&t, expected) in times.iter().zip(before) {
            let (view, rest) = at(&timeline, t);
            assert_near(view, expected.0, &format!("view at {t:?}"));
            assert_eq!(rest, SMALL, "rest at {t:?}");
        }
        assert!(
            timeline.tracks[0]
                .clips
                .iter()
                .all(|c| c.transform.zoom_rest == Some(SMALL))
        );
    }

    #[test]
    fn a_zoom_at_the_clip_end_holds_to_the_end() {
        let to = Time::from_seconds(5.0);
        let track = recording(vec![click(4_500, 1500.0, 900.0)]);
        let (spans, keys) = auto_zoom(&track, Time::ZERO, to);
        assert_eq!(keys.last(), Some(&(to - Time(1), spans[0].view)));
        assert_near(
            shown(&animated(&keys), Time::from_millis(4_900)),
            spans[0].view,
            "end of the clip",
        );
    }

    #[test]
    fn zoom_keys_stay_in_order_for_any_ramp() {
        // Clicks with irregular gaps, alternating between far apart and nearby spots.
        let gaps = [300, 900, 1_700, 2_600, 400, 3_100, 1_200, 2_000, 5_000, 150];
        let spots = [
            [100.0, 100.0],
            [1500.0, 900.0],
            [1550.0, 880.0],
            [300.0, 1000.0],
        ];
        let mut t = 0;
        let clicks = (0..40)
            .map(|i| {
                t += gaps[i % gaps.len()];
                let [x, y] = spots[i % spots.len()];
                click(t, x, y)
            })
            .collect();
        let track = recording(clicks);
        for ramp_ms in [100, 300, 600, 1_000, 2_500, 5_000] {
            for (from_ms, to_ms) in [(0, 70_000), (250, 9_000), (4_000, 30_000), (0, 1_000)] {
                let (from, to) = (Time::from_millis(from_ms), Time::from_millis(to_ms));
                let spans: Vec<ZoomSpan> = suggest_zooms(&track, from, to)
                    .iter()
                    .map(|z| ZoomSpan {
                        start: z.start - from,
                        end: z.end - from,
                        view: View {
                            center: z.center,
                            width: 640.0,
                        }
                        .clamped(CANVAS),
                    })
                    .collect();
                let keys = zoom_keyframes(&spans, CANVAS, Time::from_millis(ramp_ms), to - from);
                assert_inside_and_increasing(&keys, to - from);
            }
        }
    }
}
