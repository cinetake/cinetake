use super::{ShortcutError, Target};
use egui::{Key, KeyboardShortcut, Modifiers};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Other,
}
impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Other
        }
    }
}

/// Primary means Cmd on macOS and Ctrl elsewhere. The separate Ctrl field permits
/// physical Control shortcuts on macOS without changing their stored meaning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub key: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub primary: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub ctrl: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub alt: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub shift: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

impl Binding {
    pub fn from_shortcut(shortcut: KeyboardShortcut) -> Self {
        let m = shortcut.modifiers;
        Self {
            key: shortcut.logical_key.name().into(),
            primary: m.command || m.mac_cmd,
            ctrl: m.ctrl && !m.command,
            alt: m.alt,
            shift: m.shift,
        }
    }

    pub fn from_event(key: Key, modifiers: Modifiers, platform: Platform) -> Self {
        let primary = match platform {
            Platform::Mac => modifiers.mac_cmd || modifiers.command,
            Platform::Other => modifiers.ctrl || modifiers.command,
        };
        Self {
            key: key.name().into(),
            primary,
            ctrl: platform == Platform::Mac && modifiers.ctrl,
            alt: modifiers.alt,
            shift: modifiers.shift,
        }
    }

    pub fn for_platform(&self, platform: Platform) -> Option<KeyboardShortcut> {
        let key = Key::from_name(&self.key)?;
        let ctrl = self.ctrl || (self.primary && platform == Platform::Other);
        let mac_cmd = self.primary && platform == Platform::Mac;
        Some(KeyboardShortcut::new(
            Modifiers {
                alt: self.alt,
                shift: self.shift,
                ctrl,
                mac_cmd,
                command: if platform == Platform::Mac {
                    mac_cmd
                } else {
                    ctrl
                },
            },
            key,
        ))
    }

    /// egui's logical command pattern accepts either physical Ctrl or Cmd input.
    /// Keep physical resolution separate for conflict checking and native hotkeys.
    pub fn shortcut(&self) -> Option<KeyboardShortcut> {
        let key = Key::from_name(&self.key)?;
        Some(KeyboardShortcut::new(
            Modifiers {
                command: self.primary,
                ctrl: self.ctrl && (Platform::current() == Platform::Mac || !self.primary),
                alt: self.alt,
                shift: self.shift,
                ..Modifiers::NONE
            },
            key,
        ))
    }

    pub fn validate(&self, target: Target) -> Result<(), ShortcutError> {
        let key = Key::from_name(&self.key).ok_or(ShortcutError::InvalidKey)?;
        if key == Key::Escape && !self.primary && !self.ctrl && !self.alt && !self.shift {
            return Err(ShortcutError::ReservedEscape);
        }
        if target.is_recorder() && self.global_code().is_none() {
            return Err(ShortcutError::UnsupportedGlobalKey);
        }
        Ok(())
    }

    /// Physical keys supported by native recorder registration. Punctuation is left
    /// to editor shortcuts because its physical mapping differs between layouts.
    pub(crate) fn global_code(&self) -> Option<String> {
        let key = Key::from_name(&self.key)?;
        let name = key.name();
        if name.len() == 1 && name.as_bytes()[0].is_ascii_uppercase() {
            return Some(format!("Key{name}"));
        }
        if name.len() == 1 && name.as_bytes()[0].is_ascii_digit() {
            return Some(format!("Digit{name}"));
        }
        if name
            .strip_prefix('F')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=24).contains(&n))
        {
            return Some(name.into());
        }
        match key {
            Key::ArrowDown => Some("ArrowDown".into()),
            Key::ArrowLeft => Some("ArrowLeft".into()),
            Key::ArrowRight => Some("ArrowRight".into()),
            Key::ArrowUp => Some("ArrowUp".into()),
            Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
            | Key::Insert
            | Key::Delete
            | Key::Backspace
            | Key::Tab
            | Key::Escape
            | Key::Enter
            | Key::Space => Some(name.into()),
            _ => None,
        }
    }
}
