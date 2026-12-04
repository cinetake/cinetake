use super::*;
use ct_engine::background_masks::{MaskUnavailable, MaskUnavailableReason};
use ct_engine::export::ExportError;
use ct_model::ClipId;

#[test]
fn missing_background_masks_have_a_localized_message_with_the_source() {
    let key = "export-background-mask-unavailable";
    for language in [
        ct_i18n::Language::English,
        ct_i18n::Language::German,
        ct_i18n::Language::Russian,
    ] {
        let text = ct_i18n::Translator::new(language).format(key, None);
        assert_ne!(text, key, "{language:?} defines {key}");
    }
    let error = ExportError::BackgroundMaskUnavailable {
        unavailable: MaskUnavailable {
            clip: ClipId(3),
            source: "camera take.mkv".into(),
            reason: MaskUnavailableReason::Missing,
        },
    };
    let raw = error.to_string();
    let actual = localized_export_error(error);
    assert_ne!(actual, raw, "localized, not the engine's message");
    assert!(actual.contains("camera take.mkv"), "{actual}");
}
