//! Injected font definitions make absence and load counts independent of host I/O.
use super::*;
use std::cell::Cell;

#[test]
fn unavailable_optional_font_is_attempted_once_then_stays_idle() {
    let ctx = Context::default();
    settle(&ctx);
    let attempts = Cell::new(0);
    let mut state = FontState::default();
    assert!(state.needs_cjk_for_text("日本語"));
    state.ensure_cjk_with(&ctx, Language::English, |preferred| {
        assert_eq!(preferred, Language::ChineseSimplified);
        attempts.set(attempts.get() + 1);
        // Fixed bundled definitions contain no optional system fallback. This
        // exercises a real font update/state transition without host file I/O.
        FontDefinitions::default()
    });
    assert_eq!(attempts.get(), 1);
    assert_eq!(state.cjk_for, Some(Language::ChineseSimplified));
    assert!(ctx.has_requested_repaint());
    settle(&ctx);
    let has_missing_glyph = ctx.fonts_mut(|fonts| {
        let font = egui::FontId::proportional(14.0);
        "日本語".chars().any(|ch| !fonts.has_glyph(&font, ch))
    });
    assert!(
        has_missing_glyph,
        "bundled-only fixture must really lack CJK"
    );
    for language in [Language::English, Language::German, Language::Russian] {
        assert!(!state.needs_cjk_for_text("日本語 한글 中文"));
        state.ensure_cjk_with(&ctx, language, |_| {
            attempts.set(attempts.get() + 1);
            FontDefinitions::default()
        });
        assert!(
            !ctx.has_requested_repaint(),
            "missing fonts must not busy-loop"
        );
    }
    assert_eq!(attempts.get(), 1, "unavailable fallback stays attempted");
}

#[test]
fn explicit_cjk_preference_changes_once_and_survives_latin_ui_changes() {
    let ctx = Context::default();
    settle(&ctx);
    let mut state = FontState::default();
    let mut preferences = Vec::new();
    for language in [
        Language::Japanese,
        Language::Korean,
        Language::ChineseSimplified,
    ] {
        state.ensure_cjk_with(&ctx, language, |preferred| {
            preferences.push(preferred);
            FontDefinitions::default()
        });
        assert_eq!(state.cjk_for, Some(language));
        assert!(
            ctx.has_requested_repaint(),
            "changed preference schedules its pass"
        );
        settle(&ctx);
        assert!(!state.needs_cjk_for_text("日本語 한글 中文"));
        for latin in [Language::English, Language::German, Language::Russian] {
            // Public language-change route must retain the explicit CJK variant.
            // With matching state it must never call the real builder or do I/O.
            state.on_language_changed(&ctx, latin);
            assert_eq!(state.cjk_for, Some(language));
            assert!(!ctx.has_requested_repaint());
        }
        state.ensure_cjk_with(&ctx, language, |_| {
            panic!("unchanged CJK preference must not rebuild fonts")
        });
        assert!(!ctx.has_requested_repaint());
    }
    assert_eq!(
        preferences,
        vec![
            Language::Japanese,
            Language::Korean,
            Language::ChineseSimplified
        ]
    );
}

#[test]
fn indic_fonts_load_once_without_the_cjk_set_and_stay_after_cjk() {
    let ctx = Context::default();
    settle(&ctx);
    let mut state = FontState::default();
    assert!(state.needs_cjk_for_text("हिन्दी"));
    let mut loads = 0;
    for _ in 0..3 {
        state.ensure_indic_with(&ctx, || {
            loads += 1;
            FontDefinitions::default()
        });
    }
    assert_eq!(loads, 1, "an Indic UI loads its fonts once");
    assert!(state.indic);
    assert_eq!(state.cjk_for, None, "the CJK set stays unloaded");
    assert!(!state.needs_cjk_for_text("हिन्दी বাংলা"));
    assert!(
        state.needs_cjk_for_text("日本語"),
        "CJK text still asks for its fonts"
    );
    settle(&ctx);
    // Loading the CJK set keeps the Indic fonts.
    state.ensure_cjk_with(&ctx, Language::Japanese, |_| FontDefinitions::default());
    assert!(state.indic);
    assert!(!state.needs_cjk_for_text("日本語 हिन्दी"));
}
