//! Windows recorder registration adapter. Portable settings never store native codes.

use super::{Binding, Platform};
use global_hotkey::hotkey::{HotKey, Modifiers};

pub fn hotkey(binding: &Binding) -> Option<HotKey> {
    let key = binding.global_code()?.parse().ok()?;
    let resolved = binding.for_platform(Platform::current())?;
    let mut modifiers = Modifiers::empty();
    if resolved.modifiers.ctrl {
        modifiers |= Modifiers::CONTROL;
    }
    if resolved.modifiers.mac_cmd {
        modifiers |= Modifiers::META;
    }
    if resolved.modifiers.shift {
        modifiers |= Modifiers::SHIFT;
    }
    if resolved.modifiers.alt {
        modifiers |= Modifiers::ALT;
    }
    Some(HotKey::new(Some(modifiers), key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, KeyboardShortcut};
    use global_hotkey::hotkey::Code;

    #[test]
    fn windows_codes_preserve_modifiers_and_default_function_keys() {
        let pause = Binding::from_shortcut(KeyboardShortcut::new(egui::Modifiers::NONE, Key::F9));
        assert_eq!(hotkey(&pause), Some(HotKey::new(None, Code::F9)));
        let custom = Binding::from_shortcut(KeyboardShortcut::new(
            egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
            Key::K,
        ));
        assert_eq!(
            hotkey(&custom),
            Some(HotKey::new(
                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                Code::KeyK
            ))
        );
    }

    #[test]
    fn every_accepted_recorder_key_has_a_native_mapping() {
        for key in Key::ALL {
            let binding =
                Binding::from_shortcut(KeyboardShortcut::new(egui::Modifiers::COMMAND, *key));
            if binding
                .validate(crate::shortcuts::Target::RecorderPause)
                .is_ok()
            {
                assert!(
                    hotkey(&binding).is_some(),
                    "missing native mapping for {key:?}"
                );
            }
        }
    }
}
