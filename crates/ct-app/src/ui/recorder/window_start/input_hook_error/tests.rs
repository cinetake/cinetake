//! Local translators avoid changing the process-wide language during parallel tests.

use super::*;
use ct_capture::win::InputHookKind;
use ct_i18n::Language;

#[test]
fn typed_hook_errors_use_each_core_language_and_preserve_the_native_code() {
    for (language, mouse, keyboard, stopped) in [
        (
            Language::English,
            "Could not start mouse input logging (Windows error 1404).",
            "Could not start keystroke logging (Windows error 1404).",
            "Input logging stopped before it was ready.",
        ),
        (
            Language::German,
            "Die Aufzeichnung der Mausaktionen konnte nicht gestartet werden (Windows-Fehler 1404).",
            "Die Aufzeichnung der Tastenanschläge konnte nicht gestartet werden (Windows-Fehler 1404).",
            "Die Eingabeaufzeichnung wurde beendet, bevor sie bereit war.",
        ),
        (
            Language::Russian,
            "Не удалось начать запись действий мыши (ошибка Windows 1404).",
            "Не удалось начать запись нажатий клавиш (ошибка Windows 1404).",
            "Запись ввода завершилась до готовности.",
        ),
    ] {
        let translator = Translator::new(language);
        for (kind, expected) in [
            (InputHookKind::Mouse, mouse),
            (InputHookKind::Keyboard, keyboard),
        ] {
            assert_eq!(
                text(InputHookError::Install { kind, code: 1404 }, &translator),
                expected
            );
        }
        assert_eq!(text(InputHookError::WorkerStopped, &translator), stopped);
    }
}

#[test]
fn typed_hook_error_codes_are_not_replaced_or_locale_grouped() {
    let translator = Translator::new(Language::English);
    for code in [0, u32::MAX] {
        assert_eq!(
            text(
                InputHookError::Install {
                    kind: InputHookKind::Mouse,
                    code,
                },
                &translator,
            ),
            format!("Could not start mouse input logging (Windows error {code}).")
        );
    }
}
