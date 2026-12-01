//! Retains commands observed during rendering in their original FIFO order.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Arc;

use crossbeam_channel::Receiver;
use ct_model::Project;

use super::{AudioChange, MixerCmd, audio_change};

/// Only the worker owns these commands; polling never applies edits to the mixer.
pub(super) struct RenderCommands<'a> {
    receiver: &'a Receiver<MixerCmd>,
    pending: RefCell<&'a mut VecDeque<MixerCmd>>,
    project: RefCell<Arc<Project>>,
    paused: bool,
    interrupted: Cell<bool>,
}

impl<'a> RenderCommands<'a> {
    pub(super) fn new(
        receiver: &'a Receiver<MixerCmd>,
        pending: &'a mut VecDeque<MixerCmd>,
        project: Arc<Project>,
        paused: bool,
    ) -> Self {
        Self {
            receiver,
            pending: RefCell::new(pending),
            project: RefCell::new(project),
            paused,
            interrupted: Cell::new(false),
        }
    }

    pub(super) fn poll(&self) -> bool {
        if self.interrupted.get() {
            return true;
        }
        // Keep each check bounded even while UI edits arrive continuously.
        for _ in 0..32 {
            let Ok(command) = self.receiver.try_recv() else {
                break;
            };
            let disruptive = match &command {
                MixerCmd::Seek(_) | MixerCmd::Quit | MixerCmd::ReloadSources { .. } => true,
                MixerCmd::Project(project, _) => {
                    let change = audio_change(&self.project.borrow(), project);
                    *self.project.borrow_mut() = project.clone();
                    matches!(change, AudioChange::Layout)
                        || (self.paused && change == AudioChange::Settings)
                }
            };
            self.pending.borrow_mut().push_back(command);
            if disruptive {
                self.interrupted.set(true);
                return true;
            }
        }
        false
    }
}
