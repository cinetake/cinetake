//! Raw UI metadata only: no model resolution, normalization or selection action.
use super::super::protocol::{SelectionCaption, SelectionInfo, U64};
use crate::EditorApp;

pub(super) fn snapshot(app: &EditorApp) -> SelectionInfo {
    SelectionInfo {
        clip_count: U64(app.state.selection.len() as u64),
        caption: app
            .state
            .timeline
            .captions
            .selected
            .map_or(SelectionCaption::None, |id| SelectionCaption::Id(U64(id.0))),
    }
}
