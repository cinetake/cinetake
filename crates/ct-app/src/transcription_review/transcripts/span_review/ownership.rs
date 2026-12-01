use super::*;
use crate::scoped_editor::EditorOwner;
use ct_model::ClipId;

pub(in crate::transcription_review::transcripts) struct RangeOwner {
    document: u64,
    editor: EditorOwner,
    epoch: u64,
    scope: Vec<ClipId>,
    previous: Option<(Time, Time)>,
    displayed: (Time, Time),
}
impl RangeOwner {
    pub fn capture(app: &EditorApp, range: std::ops::Range<Time>) -> Self {
        Self {
            document: app.doc.instance_id(),
            editor: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            scope: app.doc.editor.path().to_vec(),
            previous: app.state.timeline.range,
            displayed: (range.start, range.end),
        }
    }
    pub fn displayed(&self) -> (Time, Time) {
        self.displayed
    }
    pub fn restore(self, app: &mut EditorApp) {
        if self.document == app.doc.instance_id()
            && self.editor == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.scope == app.doc.editor.path()
            && app.state.timeline.range == Some(self.displayed)
        {
            app.state.timeline.range = self.previous;
        }
    }
}
