//! User guidance is translated at the UI boundary; native diagnostics remain intact.
use ct_capture::region::RegionError;

pub(super) fn region(error: RegionError) -> String {
    ct_i18n::tr(key(&error))
}

fn key(error: &RegionError) -> &'static str {
    match error {
        RegionError::InvalidRectangle => "recorder-region-invalid",
        RegionError::InvalidMonitor => "recorder-region-invalid-display",
        RegionError::InvalidScale => "recorder-region-invalid-scale",
        RegionError::MissingMonitor => "recorder-region-missing-display",
        RegionError::ChangedMonitor => "recorder-region-display-changed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_i18n::{Language, Translator};

    #[test]
    fn all_region_guidance_uses_translated_keys_in_each_core_language() {
        let cases = [
            (RegionError::InvalidRectangle, "recorder-region-invalid"),
            (
                RegionError::InvalidMonitor,
                "recorder-region-invalid-display",
            ),
            (RegionError::InvalidScale, "recorder-region-invalid-scale"),
            (
                RegionError::MissingMonitor,
                "recorder-region-missing-display",
            ),
            (
                RegionError::ChangedMonitor,
                "recorder-region-display-changed",
            ),
        ];
        let english = Translator::new(Language::English);
        for language in [Language::English, Language::German, Language::Russian] {
            let translator = Translator::new(language);
            let keys = ct_i18n::message_ids(language);
            for (error, expected) in &cases {
                assert_eq!(key(error), *expected);
                assert!(keys.contains(*expected), "{language:?}: {expected}");
                let text = translator.format(key(error), None);
                assert!(!text.is_empty());
                assert_ne!(text, *expected);
                assert_ne!(
                    text,
                    error.to_string(),
                    "domain guidance is not a diagnostic"
                );
                if language != Language::English {
                    assert_ne!(text, english.format(expected, None));
                }
            }
        }
    }
}
