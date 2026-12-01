//! A successful native import's session-local source authority, not metadata trust.
use super::Inputs;
use crate::{EditorApp, scoped_editor::EditorOwner};
use ct_model::{MediaId, MediaItem};

pub(super) const MAX_SUCCESSFUL_IMPORTS: usize = 256;

pub(super) struct Imported {
    owner: EditorOwner,
    instance: u64,
    epoch: u64,
    item: MediaItem,
}
impl Imported {
    pub(super) fn capture(app: &EditorApp, item: MediaItem) -> Self {
        Self {
            owner: app.doc.editor.owner(),
            instance: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            item,
        }
    }
    fn current(&self, app: &EditorApp) -> bool {
        if self.owner != app.doc.editor.owner()
            || self.instance != app.doc.instance_id()
            || self.epoch != app.doc.editor.identity_epoch()
        {
            return false;
        }
        let mut items = app
            .root_project()
            .media
            .iter()
            .filter(|item| item.id == self.item.id);
        let Some(item) = items.next() else {
            return false;
        };
        items.next().is_none() && same_source(item, &self.item)
    }
}
pub(in crate::automation) fn same_source(a: &MediaItem, b: &MediaItem) -> bool {
    a.id == b.id && a.path == b.path && a.info == b.info && a.cursor == b.cursor
}
impl Inputs {
    pub(super) fn import_capacity(&self, count: usize) -> bool {
        self.imported
            .len()
            .checked_add(count)
            .is_some_and(|total| total <= MAX_SUCCESSFUL_IMPORTS)
    }
    /// Only successful adoption records qualify. Name/revision/focus are not
    /// source approval; owner/instance/epoch and unique current source fields are.
    pub fn current_import(&self, app: &EditorApp, id: MediaId) -> Option<&MediaItem> {
        self.imported
            .iter()
            .find(|record| record.item.id == id && record.current(app))
            .map(|record| &record.item)
    }
}

#[cfg(test)]
#[path = "imported/tests.rs"]
mod tests;
