use super::*;
use ct_engine::audio_levels::scopes::ScopeError;
use ct_engine::export::ExportError;
use ct_model::{ClipId, TrackId};

fn localized(error: ScopeError, key: &str) {
    let translations: Vec<_> = ct_i18n::Language::ALL
        .into_iter()
        .map(|language| ct_i18n::Translator::new(language).format(key, None))
        .collect();
    assert!(
        translations.iter().all(|text| text != key),
        "all locales define {key}"
    );
    let actual = localized_export_error(ExportError::AudioScope(error));
    assert!(
        translations.contains(&actual),
        "scoped export error is localized: {actual}"
    );
}

#[test]
fn scoped_source_failures_use_the_localized_missing_or_invalid_source_message() {
    for error in [
        ScopeError::NestingLimit,
        ScopeError::AmbiguousClip(ClipId(8)),
        ScopeError::MissingClip(ClipId(9)),
        ScopeError::NotGroup(ClipId(10)),
        ScopeError::NotVisualizer(ClipId(11)),
        ScopeError::MissingTrack(TrackId(12)),
        ScopeError::AmbiguousTrack(TrackId(13)),
        ScopeError::InvalidClock(ClipId(14)),
        ScopeError::ClockOverflow,
        ScopeError::SourceUnavailable,
    ] {
        localized(error, "audio-source-export-unavailable");
    }
}

#[test]
fn scoped_analysis_limits_use_the_shared_localized_capacity_message() {
    for error in [
        ScopeError::InvalidLimits,
        ScopeError::SourceLimit {
            requested: 17,
            limit: 16,
        },
        ScopeError::BudgetExceeded {
            requested: 80,
            limit: 79,
        },
    ] {
        localized(error, "audio-source-analysis-limit");
    }
}
