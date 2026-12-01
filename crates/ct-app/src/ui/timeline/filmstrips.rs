//! Visible filmstrip tiles stay anchored to the clip while the viewport scrolls.
use crate::{
    filmstrip::{FilmstripCache, Source, source_time},
    media_library::MediaEntry,
};
use ct_model::{Clip, ClipSource, Time};
use egui::{Color32, Painter, Pos2, Rect, pos2, vec2};

fn sample_time(clip: &Clip, timing_rect: Rect, x: f32) -> Time {
    let fraction = f64::from(x - timing_rect.left()) / f64::from(timing_rect.width());
    clip.start + Time::from_seconds(clip.duration.as_seconds() * fraction)
}

fn tiles(strip: Rect, viewport: Rect, width: f32) -> Vec<Rect> {
    let visible = strip.intersect(viewport);
    if !visible.is_positive() || !width.is_finite() || width <= 0.0 {
        return Vec::new();
    }
    let first = ((visible.left() - strip.left()) / width).floor().max(0.0);
    let count = ((visible.right() - (strip.left() + first * width)) / width).ceil() as usize;
    (0..count.min(crate::filmstrip::MAX_TEXTURES))
        .map(|index| {
            Rect::from_min_size(
                pos2(strip.left() + (first + index as f32) * width, strip.top()),
                vec2(width, strip.height()),
            )
        })
        .collect()
}

pub(super) fn draw(
    painter: &Painter,
    rect: Rect,
    timing_rect: Rect,
    clip: &Clip,
    entry: Option<&MediaEntry>,
    cache: &mut FilmstripCache,
    dimmed: bool,
) {
    if !cache.is_enabled() {
        return;
    }
    let ClipSource::Media {
        video_stream: Some(stream),
        ..
    } = clip.source
    else {
        return;
    };
    let Some(entry) = entry else {
        return;
    };
    let Some(info) = &entry.info else {
        return;
    };
    let Some(video) = info.video.iter().find(|v| v.index == stream) else {
        return;
    };
    if rect.width() <= 40.0 || rect.height() <= 20.0 {
        return;
    }
    let bottom = if clip.source.has_audio() {
        rect.center().y + 4.0
    } else {
        rect.bottom()
    };
    let strip = Rect::from_min_max(
        pos2(rect.left(), rect.top() + 14.0),
        pos2(rect.right(), bottom),
    );
    let [w, h] = if video.rotation.rem_euclid(180) == 90 {
        [video.height, video.width]
    } else {
        [video.width, video.height]
    };
    let width = (strip.height() * w.max(1) as f32 / h.max(1) as f32).clamp(24.0, 160.0);
    let source = Source {
        media: entry.id,
        generation: entry.generation(),
        path: entry.path.clone(),
        stream,
        rotation: video.rotation,
    };
    for tile in tiles(strip, painter.clip_rect(), width) {
        let at = sample_time(clip, timing_rect, tile.center().x);
        let texture = source_time(clip, at, info).and_then(|at| cache.request(&source, at));
        // A secondary stream must not temporarily show the primary stream's image.
        let fallback = info
            .video
            .first()
            .filter(|v| v.index == stream)
            .and(entry.thumbnail.as_ref());
        if let Some(texture) = texture.as_ref().or(fallback) {
            let size = texture.size_vec2();
            let scale = (tile.width() / size.x).min(tile.height() / size.y);
            let image = Rect::from_center_size(tile.center(), size * scale);
            let tint = Color32::from_white_alpha(if dimmed { 90 } else { 255 });
            painter.image(
                texture.id(),
                image,
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                tint,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_preserves_tile_samples_and_only_requests_visible_tiles() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 40.0));
        let viewport = Rect::from_min_max(pos2(240.0, 0.0), pos2(440.0, 40.0));
        let cells = tiles(rect, viewport, 100.0);
        assert_eq!(cells.len(), 3);
        assert_eq!(
            cells.iter().map(|r| r.center().x).collect::<Vec<_>>(),
            [250.0, 350.0, 450.0]
        );
        let shifted = tiles(rect.translate(vec2(-20.0, 0.0)), viewport, 100.0);
        assert_eq!(shifted.len(), 3);
        assert_eq!(shifted[0].center().x + 20.0, cells[0].center().x);
        assert!(tiles(rect, viewport.translate(vec2(2000.0, 0.0)), 100.0).is_empty());
    }

    #[test]
    fn partial_last_tile_keeps_the_full_sample_cell_and_output_is_bounded() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(135.0, 40.0));
        let cells = tiles(rect, rect, 100.0);
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[1].width(), 100.0);
        let huge = Rect::from_min_size(Pos2::ZERO, vec2(100_000.0, 40.0));
        assert!(tiles(huge, huge, 1.0).len() <= crate::filmstrip::MAX_TEXTURES);
    }

    #[test]
    fn paint_insets_do_not_shift_the_timeline_sample_clock() {
        let clip = Clip::new(
            Time::from_seconds(10.0),
            Time::from_seconds(4.0),
            ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        let outer = Rect::from_min_size(pos2(100.0, 0.0), vec2(400.0, 40.0));
        assert_eq!(sample_time(&clip, outer, 200.0), Time::from_seconds(11.0));
        let inner = outer.shrink(2.0);
        let cells = tiles(inner, inner, 100.0);
        let x = cells[0].center().x;
        assert_eq!(sample_time(&clip, outer, x), Time::from_seconds(10.52));
        assert_eq!(
            sample_time(&clip, outer.translate(vec2(-20.0, 0.0)), x - 20.0),
            sample_time(&clip, outer, x)
        );
    }
}
