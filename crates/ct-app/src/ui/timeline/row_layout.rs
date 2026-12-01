//! Variable-height timeline lanes, ordered with the highest model track on top.

#[derive(Debug, Default, Clone)]
pub(super) struct RowLayout {
    rows: Vec<(f32, f32)>,
    pub total: f32,
}

impl RowLayout {
    pub fn new(heights: impl IntoIterator<Item = f32>) -> Self {
        let mut rows: Vec<_> = heights.into_iter().map(|height| (0.0, height)).collect();
        let mut total = 0.0;
        for (top, height) in rows.iter_mut().rev() {
            *top = total;
            total += *height;
        }
        Self { rows, total }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn row(&self, index: usize) -> (f32, f32) {
        self.rows.get(index).copied().unwrap_or_default()
    }

    pub fn track_at(&self, offset: f32) -> usize {
        self.rows
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (top, height))| offset < top + height)
            .map_or(0, |(index, _)| index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unequal_lanes_share_geometry_for_painting_scrolling_and_hit_testing() {
        let rows = RowLayout::new([58.0, 120.0, 96.0]);
        assert_eq!(rows.total, 274.0);
        assert_eq!(rows.row(2), (0.0, 96.0));
        assert_eq!(rows.row(1), (96.0, 120.0));
        assert_eq!(rows.row(0), (216.0, 58.0));
        for (offset, expected) in [
            (-1.0, 2),
            (95.9, 2),
            (96.0, 1),
            (215.9, 1),
            (216.0, 0),
            (999.0, 0),
        ] {
            assert_eq!(rows.track_at(offset), expected);
        }
        assert_eq!(RowLayout::default().track_at(10.0), 0);
    }
}
