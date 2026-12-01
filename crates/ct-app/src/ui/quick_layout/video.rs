//! The layout borrows the main player's current representation, not another decoder.
use super::{EditorApp, State};
use ct_engine::TimelinePlayer;
use ct_model::ClipId;
use ct_render::ImageData;

pub(super) struct Frames {
    current: bool,
    ready: bool,
    requested: bool,
}

impl Frames {
    pub(super) fn new(app: &EditorApp, state: &State) -> Self {
        Self {
            current: app.project() == &state.original
                && app.player.project().as_ref() == app.project()
                && app.player.position() == state.time
                && app.composition_levels.stamp() == state.audio_stamp,
            ready: app.player.frames_ready(),
            requested: false,
        }
    }

    pub(super) fn get(&mut self, player: &TimelinePlayer, id: ClipId) -> Option<ImageData> {
        self.requested = true;
        (self.current && self.ready)
            .then(|| player.frame(id))
            .flatten()
    }

    pub(super) fn is_stale(&self) -> bool {
        self.requested && !self.current
    }
}
