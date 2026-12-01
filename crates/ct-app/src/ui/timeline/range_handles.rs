//! Independent range endpoints are view state, never model-editing gestures.

use super::*;

const WIDTH: f32 = 14.0;
const HEIGHT: f32 = 13.0;

#[derive(Debug, Clone, Copy, Hash)]
enum Endpoint {
    Start,
    End,
}

impl Endpoint {
    fn label(self) -> String {
        tr(match self {
            Self::Start => "timeline-range-start",
            Self::End => "timeline-range-end",
        })
    }

    fn time(self, range: (Time, Time)) -> Time {
        match self {
            Self::Start => range.0,
            Self::End => range.1,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct Owner {
    document: u64,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
}

impl Owner {
    fn of(app: &EditorApp) -> Self {
        Self {
            document: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.editor.path().to_vec(),
        }
    }
}

#[derive(Debug)]
pub(super) struct RangeDrag {
    owner: Owner,
    endpoint: Endpoint,
    original: (Time, Time),
    expected: (Time, Time),
    press_x: f32,
    scroll: f32,
    zoom: f32,
    ruler: Rect,
    moved: bool,
}

fn valid(range: (Time, Time)) -> bool {
    range.0 >= Time::ZERO && range.0 < range.1
}

/// Close endpoints share a pair of adjacent grips with leaders to their actual
/// times. The hit rectangles never overlap, including a one-tick range at zero.
fn grips(state: &TimelineState, geo: &Geo) -> Vec<(Endpoint, Rect, f32)> {
    let Some(range) = state.range.filter(|range| valid(*range)) else {
        return Vec::new();
    };
    if geo.ruler.width() < 2.0 * (WIDTH + 1.0) {
        return Vec::new();
    }
    let mut grips: Vec<_> = [Endpoint::Start, Endpoint::End]
        .into_iter()
        .filter_map(|endpoint| {
            let x = state.x_of(endpoint.time(range), geo.ruler.left());
            geo.ruler.x_range().contains(x).then(|| {
                let center = x.clamp(
                    geo.ruler.left() + WIDTH / 2.0,
                    geo.ruler.right() - WIDTH / 2.0,
                );
                let rect = Rect::from_center_size(
                    pos2(center, geo.ruler.bottom() - HEIGHT / 2.0),
                    vec2(WIDTH, HEIGHT),
                );
                (endpoint, rect, x)
            })
        })
        .collect();
    if grips.len() == 2 && grips[0].1.right() >= grips[1].1.left() {
        let middle = ((grips[0].2 + grips[1].2) / 2.0).clamp(
            geo.ruler.left() + WIDTH + 1.0,
            geo.ruler.right() - WIDTH - 1.0,
        );
        let y = grips[0].1.center().y;
        grips[0].1.set_center(pos2(middle - (WIDTH + 1.0) / 2.0, y));
        grips[1].1.set_center(pos2(middle + (WIDTH + 1.0) / 2.0, y));
    }
    grips
}

/// Explicit ownership also protects against background responses computed from
/// the previous egui pass. Capture only a fresh primary press, never a late drag
/// threshold after navigation or replacement of the document.
pub(super) fn interact(ui: &mut Ui, app: &mut EditorApp, geo: &Geo) -> bool {
    let mut claimed = matches!(app.state.timeline.drag, Some(Drag::RangeEdge(_)));
    for (endpoint, rect, _) in grips(&app.state.timeline, geo) {
        let owner = Owner::of(app);
        let response = ui.interact(
            rect,
            ui.id().with(("range_endpoint", &owner, endpoint)),
            Sense::click_and_drag(),
        );
        let label = endpoint.label();
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        accessible_name(&response, &label);
        claimed |= response.is_pointer_button_down_on() || response.clicked() || response.dragged();
        if app.state.timeline.drag.is_none()
            && response.is_pointer_button_down_on()
            && ui.input(|i| i.pointer.primary_pressed())
            && let Some(press) = ui.input(|i| i.pointer.press_origin())
            && let Some(range) = app.state.timeline.range
        {
            app.state.timeline.drag = Some(Drag::RangeEdge(RangeDrag {
                owner,
                endpoint,
                original: range,
                expected: range,
                press_x: press.x,
                scroll: app.state.timeline.scroll_seconds,
                zoom: app.state.timeline.pixels_per_second,
                ruler: geo.ruler,
                moved: false,
            }));
            claimed = true;
        }
        let time = app
            .state
            .timeline
            .range
            .map(|r| endpoint.time(r))
            .unwrap_or_default();
        response
            .on_hover_cursor(CursorIcon::ResizeHorizontal)
            .on_hover_text(format!("{label}: {}", time.timecode(app.frame_rate())));
    }
    claimed
}

pub(super) fn continue_drag(
    ui: &Ui,
    app: &mut EditorApp,
    geo: &Geo,
    pointer: Option<Pos2>,
    mut drag: RangeDrag,
) {
    app.state.timeline.snap_line = None;
    if drag.owner != Owner::of(app)
        || app.state.timeline.range != Some(drag.expected)
        || app.state.timeline.pixels_per_second != drag.zoom
        || geo.ruler != drag.ruler
    {
        return;
    }
    let down = ui.input(|i| i.pointer.primary_down());
    if !down && !ui.input(|i| i.pointer.primary_released()) {
        return;
    }
    if let Some(p) = pointer {
        drag.moved |= p.x != drag.press_x;
        if drag.moved {
            if down {
                let step = if p.x > geo.ruler.right() - 10.0 {
                    4.0 / drag.zoom
                } else if p.x < geo.ruler.left() + 10.0 {
                    -4.0 / drag.zoom
                } else {
                    0.0
                };
                app.state.timeline.scroll_seconds =
                    (app.state.timeline.scroll_seconds + step).max(0.0);
            }
            let seconds = f64::from(p.x - drag.press_x) / f64::from(drag.zoom)
                + f64::from(app.state.timeline.scroll_seconds)
                - f64::from(drag.scroll);
            let original = drag.endpoint.time(drag.original);
            let time = Time(
                original
                    .0
                    .saturating_add(Time::from_seconds(seconds).0)
                    .max(0),
            );
            let targets = snap_targets(&app.project().timeline, &[], app.state.playhead);
            let snapped = snap_time(app, time, &targets);
            let range = match drag.endpoint {
                Endpoint::Start => (snapped.min(drag.original.1 - Time(1)), drag.original.1),
                Endpoint::End => (drag.original.0, snapped.max(drag.original.0 + Time(1))),
            };
            if drag.endpoint.time(range) != snapped {
                app.state.timeline.snap_line = None;
            }
            app.state.timeline.range = Some(range);
            drag.expected = range;
        }
    }
    // A release without a pointer position must retire the controller too.
    if down {
        app.state.timeline.drag = Some(Drag::RangeEdge(drag));
        ui.ctx().request_repaint();
    } else {
        app.state.timeline.snap_line = None;
    }
}

pub(super) fn paint(ui: &Ui, app: &EditorApp, geo: &Geo) {
    let painter = ui.painter_at(geo.ruler);
    for (endpoint, rect, x) in grips(&app.state.timeline, geo) {
        painter.line_segment(
            [pos2(x, rect.top() - 2.0), rect.center_top()],
            Stroke::new(1.0, brand::ACCENT_HOVER),
        );
        painter.rect_filled(rect.shrink(0.5), 2, brand::ACCENT);
        let direction = match endpoint {
            Endpoint::Start => 1.0,
            Endpoint::End => -1.0,
        };
        let center = rect.center();
        painter.add(egui::Shape::line(
            vec![
                center + vec2(-2.0 * direction, -3.0),
                center + vec2(2.0 * direction, 0.0),
                center + vec2(-2.0 * direction, 3.0),
            ],
            Stroke::new(1.5, Color32::WHITE),
        ));
    }
}

#[cfg(test)]
mod lifecycle_tests;
