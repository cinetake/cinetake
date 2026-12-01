//! The feature registry of format version 1.0 (spec Appendix B).

/// Every feature of version 1.0 with what a reader without it does when the package
/// declares it optional; `None` where the feature can only be required.
pub const FEATURES: [(&str, Option<&str>); 15] = [
    ("overlays", None),
    ("imageSequences", None),
    ("transitions.dissolve", Some("hard cut at the cut point")),
    (
        "transitions.motion",
        Some("crossfade if transitions.dissolve is supported, otherwise hard cut"),
    ),
    (
        "transitions.clockWipe",
        Some("wipe if transitions.motion is supported, otherwise its fallback"),
    ),
    ("playback.speed", None),
    ("playback.speedMicro", None),
    ("playback.reverse", None),
    ("playback.hold", None),
    ("audioMix", None),
    ("loudness", Some("no loudness normalization")),
    (
        "captionStyles.font",
        Some("the reader's default sans-serif font; line breaks may differ"),
    ),
    (
        "captionStyles.background",
        Some("no caption background and no shadow"),
    ),
    (
        "captionStyles.wordEmphasis",
        Some("wordEmphasis none (static captions)"),
    ),
    (
        "multiLanguage",
        Some(
            "only the caption track and audio tracks of the package language, otherwise the first",
        ),
    ),
];

pub fn known(id: &str) -> bool {
    FEATURES.iter().any(|(name, _)| *name == id)
}

/// The fallback of a known feature that has one.
pub fn fallback(id: &str) -> Option<&'static str> {
    FEATURES
        .iter()
        .find(|(name, _)| *name == id)
        .and_then(|(_, fallback)| *fallback)
}

/// Whether a known feature has no fallback and so can only be required.
pub fn required_only(id: &str) -> bool {
    known(id) && fallback(id).is_none()
}
