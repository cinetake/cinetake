//! Portable, persistent command bindings shared by dispatch and shortcut labels.

use std::collections::{BTreeMap, HashSet};

use egui::{Key, KeyboardShortcut, Modifiers};
use serde::{Deserialize, Serialize};

use crate::actions::Action;

mod binding;
pub use binding::{Binding, Platform};
#[cfg(windows)]
pub mod native;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Action(Action),
    RecorderPause,
    RecorderStop,
    RecorderMarker,
}

impl Target {
    pub fn all() -> Vec<Self> {
        Action::offered()
            .map(Self::Action)
            .chain([
                Self::RecorderPause,
                Self::RecorderStop,
                Self::RecorderMarker,
            ])
            .collect()
    }

    pub fn stable_id(self) -> String {
        match self {
            Self::Action(action) => action.stable_id(),
            Self::RecorderPause => "recording.pause".into(),
            Self::RecorderStop => "recording.stop".into(),
            Self::RecorderMarker => "recording.marker".into(),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Action(action) => action.label(),
            Self::RecorderPause => ct_i18n::tr("shortcut-recorder-pause"),
            Self::RecorderStop => ct_i18n::tr("shortcut-recorder-stop"),
            Self::RecorderMarker => ct_i18n::tr("shortcut-recorder-marker"),
        }
    }

    pub fn is_recorder(self) -> bool {
        !matches!(self, Self::Action(_))
    }

    fn defaults(self) -> Vec<Binding> {
        match self {
            Self::Action(action) => action
                .shortcut()
                .into_iter()
                .chain(action.alternate_shortcuts().iter().copied())
                .map(Binding::from_shortcut)
                .collect(),
            Self::RecorderPause => vec![Binding::from_shortcut(KeyboardShortcut::new(
                Modifiers::NONE,
                Key::F9,
            ))],
            Self::RecorderStop => vec![Binding::from_shortcut(KeyboardShortcut::new(
                Modifiers::NONE,
                Key::F10,
            ))],
            Self::RecorderMarker => vec![Binding::from_shortcut(KeyboardShortcut::new(
                Modifiers::COMMAND,
                Key::F8,
            ))],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutError {
    InvalidKey,
    ReservedEscape,
    UnsupportedGlobalKey,
    Conflict(Target),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutSettings {
    /// Absence retains defaults and aliases; null explicitly disables a command.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    overrides: BTreeMap<String, Option<Binding>>,
}

impl ShortcutSettings {
    pub fn is_default(&self) -> bool {
        self.overrides.is_empty()
    }
    pub fn is_overridden(&self, target: Target) -> bool {
        self.overrides.contains_key(&target.stable_id())
    }

    pub fn bindings(&self, target: Target) -> Vec<Binding> {
        match self.overrides.get(&target.stable_id()) {
            Some(None) => Vec::new(),
            Some(Some(binding)) if binding.validate(target).is_ok() => vec![binding.clone()],
            None if target == Target::RecorderMarker && self.marker_default_is_claimed() => {
                Vec::new()
            }
            _ => target.defaults(),
        }
    }

    /// New defaults must not take a physical chord from an older explicit binding.
    fn marker_default_is_claimed(&self) -> bool {
        let platform = Platform::current();
        let wanted = Target::RecorderMarker.defaults()[0].for_platform(platform);
        Target::all()
            .into_iter()
            .filter(|target| *target != Target::RecorderMarker)
            .any(|target| {
                self.overrides
                    .get(&target.stable_id())
                    .and_then(Option::as_ref)
                    .is_some_and(|binding| {
                        binding.validate(target).is_ok() && binding.for_platform(platform) == wanted
                    })
            })
    }

    pub fn primary(&self, action: Action) -> Option<KeyboardShortcut> {
        let table = self.table();
        self.bindings(Target::Action(action))
            .into_iter()
            .filter_map(|binding| binding.shortcut())
            .find(|shortcut| table.contains(&(*shortcut, action)))
    }

    /// One action per physical chord, even when a hand-edited file contains conflicts.
    /// More specific modifiers come first because egui accepts extra Shift/Alt.
    pub fn table(&self) -> Vec<(KeyboardShortcut, Action)> {
        let platform = Platform::current();
        let mut used = HashSet::new();
        for target in [
            Target::RecorderPause,
            Target::RecorderStop,
            Target::RecorderMarker,
        ] {
            for binding in self.bindings(target) {
                if let Some(shortcut) = binding.for_platform(platform) {
                    used.insert(shortcut);
                }
            }
        }
        let mut actions = Action::ALL.to_vec();
        actions.sort_by_key(|action| !self.is_overridden(Target::Action(*action)));
        let mut table = Vec::new();
        for action in actions {
            for binding in self.bindings(Target::Action(action)) {
                if let Some(shortcut) = binding.for_platform(platform)
                    && used.insert(shortcut)
                {
                    table.push((binding.shortcut().expect("validated key"), action));
                }
            }
        }
        table.sort_by_key(|(shortcut, _)| std::cmp::Reverse(modifier_count(shortcut.modifiers)));
        table
    }

    pub fn set(&mut self, target: Target, binding: Option<Binding>) -> Result<(), ShortcutError> {
        if let Some(binding) = &binding {
            binding.validate(target)?;
            let wanted = binding.for_platform(Platform::current());
            for other in Target::all().into_iter().filter(|other| *other != target) {
                if self
                    .bindings(other)
                    .iter()
                    .any(|binding| binding.for_platform(Platform::current()) == wanted)
                {
                    return Err(ShortcutError::Conflict(other));
                }
            }
        }
        if binding.is_some() && target.defaults().first() == binding.as_ref() {
            self.reset_checked(target)?;
        } else {
            self.overrides.insert(target.stable_id(), binding);
        }
        Ok(())
    }

    pub fn reset(&mut self, target: Target) {
        self.overrides.remove(&target.stable_id());
    }
    /// Restoring aliases is atomic and cannot silently steal another assignment.
    pub fn reset_checked(&mut self, target: Target) -> Result<(), ShortcutError> {
        for default in target.defaults() {
            let wanted = default.for_platform(Platform::current());
            for other in Target::all().into_iter().filter(|other| *other != target) {
                if self
                    .bindings(other)
                    .iter()
                    .any(|binding| binding.for_platform(Platform::current()) == wanted)
                {
                    return Err(ShortcutError::Conflict(other));
                }
            }
        }
        self.reset(target);
        Ok(())
    }
    pub fn reset_all(&mut self) {
        self.overrides.clear();
    }
}

fn modifier_count(modifiers: Modifiers) -> u8 {
    modifiers.alt as u8
        + modifiers.shift as u8
        + modifiers.ctrl as u8
        + modifiers.mac_cmd as u8
        + modifiers.command as u8
}

/// Text fields retain character input and their standard editing/navigation chords,
/// even if a non-editing application action was assigned to one of those chords.
pub fn available_while_typing(shortcut: KeyboardShortcut) -> bool {
    let m = shortcut.modifiers;
    if !(m.command || m.ctrl || m.mac_cmd) || (m.alt && (m.command || m.ctrl)) {
        return false;
    }
    !matches!(
        shortcut.logical_key,
        Key::A
            | Key::C
            | Key::V
            | Key::X
            | Key::Y
            | Key::Z
            | Key::Backspace
            | Key::Delete
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
            | Key::Enter
    )
}

#[derive(Default)]
pub struct ShortcutEditorState {
    pub open: bool,
    pub search: String,
    pub capture: Option<Target>,
    pub error: Option<ShortcutError>,
}
