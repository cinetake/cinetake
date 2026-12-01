//! Copy the actual focused UI values without normalization or model inference.
use crate::EditorApp;

use super::super::protocol::{I64, InspectionRange, InspectionView};

pub(super) fn snapshot(app: &EditorApp) -> InspectionView {
    InspectionView {
        playhead: I64(app.state.playhead.ticks()),
        range: app
            .state
            .timeline
            .range
            .map(|(start, end)| InspectionRange {
                start: I64(start.ticks()),
                end: I64(end.ticks()),
            }),
    }
}
