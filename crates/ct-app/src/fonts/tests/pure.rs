//! Literal script examples, independent of interval matching implementation.
use super::*;

#[test]
fn presented_east_asian_scripts_and_forms_request_optional_fonts() {
    let state = FontState::default();
    for text in [
        "日本語",
        "中文",
        "あいう",
        "カナ",
        "ｶﾅ",
        "한글",
        "ᄀ",
        "ㄱ",
        "ㄅ",
        "。、「」",
        "ＡＢＣ",
        "\u{f900}",
        "\u{20000}",
        "\u{2f800}",
        "\u{30000}",
        "Latin prefix\n日本語 second line",
    ] {
        assert!(state.needs_cjk_for_text(text), "visible text: {text:?}");
    }
}

#[test]
fn half_width_japanese_punctuation_alone_requests_optional_fonts() {
    let state = FontState::default();
    // FF61..FF64 are visible half-width ideographic stop, brackets and comma.
    // Test each alone so a neighboring kana character cannot mask a missing range.
    for text in ["｡", "｢", "｣", "､"] {
        assert!(
            state.needs_cjk_for_text(text),
            "half-width Japanese punctuation must request fallback: {text:?}"
        );
    }
}

#[test]
fn presented_indic_scripts_request_optional_fonts() {
    // Indic fonts are large and load with the optional CJK set.
    let state = FontState::default();
    for text in [
        "हिन्दी",
        "বাংলা",
        "தமிழ்",
        "తెలుగు",
        "ಕನ್ನಡ",
        "മലയാളം",
        "සිංහල",
        "Latin ਪੰਜਾਬੀ",
    ] {
        assert!(state.needs_cjk_for_text(text), "visible text: {text:?}");
    }
}

#[test]
fn unrelated_text_does_not_request_cjk_fonts() {
    let state = FontState::default();
    for text in [
        "",
        " \n\t",
        "English 123",
        "Grüße",
        "Привет",
        "Ελληνικά",
        "العربية",
        "עברית",
        "🙂 🎥",
        "a\u{301}",
        "music 𝄞",
    ] {
        assert!(!state.needs_cjk_for_text(text), "unrelated text: {text:?}");
    }
}
