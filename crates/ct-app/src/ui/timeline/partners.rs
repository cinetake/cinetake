//! Paint-only relationships in the focused timeline, never operation target previews.

use std::collections::{HashMap, HashSet};

use ct_i18n::tr;
use ct_model::{ClipId, Timeline};
use egui::{Painter, Rect, Response, Stroke, pos2};

use crate::theme::brand;
use crate::ui::widgets::accessible_name;

pub(super) struct Partners {
    related: HashSet<ClipId>,
}

impl Partners {
    pub(super) fn new(timeline: &Timeline, selection: &[ClipId]) -> Self {
        let mut present = HashSet::new();
        let mut links = HashMap::new();
        let mut groups = HashMap::new();
        for track in &timeline.tracks {
            for clip in &track.clips {
                present.insert(clip.id);
                if let Some(link) = clip.edit_link {
                    *links.entry(link).or_insert(0) += 1;
                }
                if !track.locked
                    && let Some(group) = clip.sync_group
                {
                    *groups.entry(group).or_insert(0) += 1;
                }
            }
        }
        let selected: Vec<_> = selection
            .iter()
            .copied()
            .filter(|id| present.contains(id))
            .collect();
        // One closure for the whole paint. Explicit locked links remain included;
        // the model excludes locked recording edges. No media/clock heuristics.
        let reached: HashSet<_> = timeline.edit_group_ids(&selected).into_iter().collect();
        let related = timeline
            .tracks
            .iter()
            .flat_map(|track| {
                let links = &links;
                let groups = &groups;
                let reached = &reached;
                track
                    .clips
                    .iter()
                    .filter(move |clip| {
                        reached.contains(&clip.id)
                            && (clip.edit_link.is_some_and(|link| links[&link] > 1)
                                || (!track.locked
                                    && clip.sync_group.is_some_and(|group| groups[&group] > 1)))
                    })
                    .map(|clip| clip.id)
            })
            .collect();
        Self { related }
    }

    pub(super) fn contains(&self, id: ClipId) -> bool {
        self.related.contains(&id)
    }
}

/// The clip's existing hit target carries the explanation, including when too
/// narrow to show the noninteractive chain glyph. Selection remains independent.
pub(super) fn describe(
    response: Response,
    name: &str,
    selected: bool,
    related: bool,
    locked: bool,
) -> Response {
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, name));
    accessible_name(&response, name);
    if !related {
        return response;
    }
    let label = tr(if locked {
        "timeline-linked-locked"
    } else if selected {
        "timeline-linked-clip"
    } else {
        "timeline-linked-partner"
    });
    let mut description = format!("{label}. {}", tr("timeline-linked-scope"));
    if locked {
        description.push_str(&format!(" {}", tr("timeline-linked-locked-hint")));
    }
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_description(description.as_str())
    });
    response.on_hover_text(description)
}

/// Clip each segment before generating dashes: extreme zoom must not allocate
/// offscreen shapes proportional to a long clip's entire duration.
pub(super) fn outline(painter: &Painter, rect: Rect, locked: bool) {
    let stroke = Stroke::new(
        2.0,
        if locked {
            brand::PLAYHEAD
        } else {
            brand::ACCENT_HOVER
        },
    );
    if rect.width() <= 4.0 {
        // A subpixel-duration clip is painted at least two points wide. Keep its
        // relationship visible even when there is no room for dashes or a glyph.
        painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
        return;
    }
    let rect = rect.shrink(1.0);
    let visible = rect.intersect(painter.clip_rect());
    if !visible.is_positive() {
        return;
    }
    for y in [rect.top(), rect.bottom()] {
        if y >= visible.top() && y <= visible.bottom() {
            painter.extend(egui::Shape::dashed_line(
                &[pos2(visible.left(), y), pos2(visible.right(), y)],
                stroke,
                6.0,
                4.0,
            ));
        }
    }
    for x in [rect.left(), rect.right()] {
        if x >= visible.left() && x <= visible.right() {
            painter.extend(egui::Shape::dashed_line(
                &[pos2(x, visible.top()), pos2(x, visible.bottom())],
                stroke,
                6.0,
                4.0,
            ));
        }
    }
}

#[cfg(test)]
mod tests;
