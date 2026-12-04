use super::*;

mod format_safety;

#[test]
fn all_resources_parse_without_errors() {
    for language in Language::ALL {
        for (name, source) in language.sources() {
            if let Err((_, errors)) = FluentResource::try_new((*source).to_owned()) {
                panic!("{}/{name} has syntax errors: {errors:?}", language.code());
            }
        }
    }
}

#[test]
fn core_languages_have_exactly_the_reference_keys() {
    let reference = message_ids(Language::English);
    assert!(!reference.is_empty());
    for language in Language::ALL.into_iter().filter(|l| l.is_core()) {
        let ids = message_ids(language);
        let missing: Vec<_> = reference.difference(&ids).collect();
        let extra: Vec<_> = ids.difference(&reference).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "{}: missing {missing:?}, extra {extra:?}",
            language.code()
        );
    }
}

#[test]
fn no_language_has_stale_keys() {
    let reference = message_ids(Language::English);
    for language in Language::ALL {
        let ids = message_ids(language);
        let extra: Vec<_> = ids.difference(&reference).collect();
        assert!(
            extra.is_empty(),
            "{}: stale keys {extra:?}",
            language.code()
        );
    }
}

/// Release gate: run with `cargo test -p ct-i18n -- --ignored` before tagging a release.
#[test]
#[ignore = "release gate; non-core languages may lag behind during development"]
fn release_gate_all_languages_complete() {
    let incomplete: Vec<_> = Language::ALL
        .into_iter()
        .map(|l| (l.code(), translation_coverage(l)))
        .filter(|(_, c)| *c < 1.0)
        .collect();
    assert!(
        incomplete.is_empty(),
        "incomplete translations: {incomplete:?}"
    );
}

#[test]
fn language_codes_are_valid_and_unique() {
    let mut seen = std::collections::HashSet::new();
    for language in Language::ALL {
        assert!(
            seen.insert(language.code()),
            "duplicate {}",
            language.code()
        );
        let parsed: unic_langid::LanguageIdentifier = language.code().parse().unwrap();
        assert_eq!(parsed.to_string(), language.code());
    }
}

#[test]
fn russian_plural_forms() {
    let t = Translator::new(Language::Russian);
    let fmt = |n: i64| {
        let mut args = FluentArgs::new();
        args.set("count", n);
        t.format("media-items-count", Some(&args))
    };
    assert_eq!(fmt(1), "1 элемент");
    assert_eq!(fmt(3), "3 элемента");
    assert_eq!(fmt(5), "5 элементов");
    assert_eq!(fmt(21), "21 элемент");
    assert_eq!(fmt(24), "24 элемента");
    assert_eq!(fmt(11), "11 элементов");
}

#[test]
fn polish_and_ukrainian_plural_forms() {
    let check = |language: Language, expected: [(i64, &str); 4]| {
        let t = Translator::new(language);
        for (n, text) in expected {
            let mut args = FluentArgs::new();
            args.set("count", n);
            assert_eq!(t.format("media-items-count", Some(&args)), text);
        }
    };
    check(
        Language::Polish,
        [
            (1, "1 element"),
            (3, "3 elementy"),
            (5, "5 elementów"),
            (22, "22 elementy"),
        ],
    );
    check(
        Language::Ukrainian,
        [
            (1, "1 елемент"),
            (3, "3 елементи"),
            (5, "5 елементів"),
            (21, "21 елемент"),
        ],
    );
}

#[test]
fn german_and_english_plural_forms() {
    let de = Translator::new(Language::German);
    let en = Translator::new(Language::English);
    let mut one = FluentArgs::new();
    one.set("count", 1);
    let mut many = FluentArgs::new();
    many.set("count", 7);
    assert_eq!(de.format("media-items-count", Some(&one)), "1 Element");
    assert_eq!(de.format("media-items-count", Some(&many)), "7 Elemente");
    assert_eq!(en.format("media-items-count", Some(&one)), "1 item");
    assert_eq!(en.format("media-items-count", Some(&many)), "7 items");
}

#[test]
fn placeables_are_not_wrapped_in_isolation_marks() {
    let t = Translator::new(Language::English);
    let mut args = FluentArgs::new();
    args.set("app", "Cinetake");
    assert_eq!(t.format("action-about", Some(&args)), "About Cinetake");
}

#[test]
fn arabic_hebrew_and_persian_are_the_right_to_left_languages() {
    let rtl: Vec<_> = Language::ALL.into_iter().filter(|l| l.is_rtl()).collect();
    assert_eq!(rtl, [Language::Arabic, Language::Hebrew, Language::Persian]);
    for (language, code, name) in [
        (Language::Arabic, "ar", "العربية"),
        (Language::Hebrew, "he", "עברית"),
        (Language::Persian, "fa", "فارسی"),
    ] {
        assert_eq!(language.code(), code);
        assert_eq!(language.native_name(), name);
        assert!(!language.needs_cjk_font());
    }
}

#[test]
fn arabic_plural_forms_use_all_six_categories() {
    let t = Translator::new(Language::Arabic);
    let fmt = |n: i64| {
        let mut args = FluentArgs::new();
        args.set("count", n);
        t.format("media-items-count", Some(&args))
    };
    let isolated = |n: i64| format!("\u{2068}{n}\u{2069}");
    assert_eq!(fmt(0), "لا توجد عناصر");
    assert_eq!(fmt(1), "عنصر واحد");
    assert_eq!(fmt(2), "عنصران");
    assert_eq!(fmt(3), format!("{} عناصر", isolated(3)));
    assert_eq!(fmt(10), format!("{} عناصر", isolated(10)));
    assert_eq!(fmt(11), format!("{} عنصرًا", isolated(11)));
    assert_eq!(fmt(99), format!("{} عنصرًا", isolated(99)));
    assert_eq!(fmt(100), format!("{} عنصر", isolated(100)));
}

#[test]
fn hebrew_and_persian_plural_forms() {
    let format = |language: Language, id: &str, n: i64| {
        let mut args = FluentArgs::new();
        args.set("count", n);
        Translator::new(language).format(id, Some(&args))
    };
    let isolated = |n: i64| format!("\u{2068}{n}\u{2069}");
    // Hebrew: one, two, many (multiples of ten above ten) and other.
    assert_eq!(format(Language::Hebrew, "media-items-count", 1), "פריט אחד");
    assert_eq!(
        format(Language::Hebrew, "media-items-count", 2),
        "שני פריטים"
    );
    for n in [3, 11, 20, 100] {
        assert_eq!(
            format(Language::Hebrew, "media-items-count", n),
            format!("{} פריטים", isolated(n))
        );
    }
    // Persian: zero and one share the singular branch.
    let one = format(Language::Persian, "cursor-data-missing", 1);
    assert_eq!(
        format(Language::Persian, "cursor-data-missing", 0),
        one.replace('1', "0")
    );
    let other = format(Language::Persian, "cursor-data-missing", 2);
    assert_ne!(one.replace('1', "2"), other);
    assert!(
        other.contains("ضبط‌های"),
        "plural with its zero width non-joiner: {other}"
    );
}

#[test]
fn hindi_plural_forms_and_left_to_right_strings() {
    let t = Translator::new(Language::Hindi);
    let format = |n: i64| {
        let mut args = FluentArgs::new();
        args.set("count", n);
        t.format("cursor-data-missing", Some(&args))
    };
    // Zero and one share the singular branch; Hindi needs no isolation marks.
    assert!(format(0).starts_with("0 कर्सर डेटा फ़ाइल अनुपलब्ध है"));
    assert!(format(1).starts_with("1 कर्सर डेटा फ़ाइल अनुपलब्ध है"));
    assert!(format(2).starts_with("2 कर्सर डेटा फ़ाइलें अनुपलब्ध हैं"));
    assert!(format(2).ends_with('।'));
    assert!(!Language::Hindi.is_rtl());
    assert!(Language::Hindi.needs_indic_font());
    assert!(!Language::Hindi.needs_cjk_font());
    assert_eq!(Language::Hindi.native_name(), "हिन्दी");
}

#[test]
fn arabic_isolates_placeables_and_stays_a_right_to_left_paragraph() {
    let t = Translator::new(Language::Arabic);
    let mut args = FluentArgs::new();
    args.set("app", "Cinetake");
    // The Latin name keeps its own direction inside the Arabic sentence. The first
    // strong letter outside the isolate is Arabic, so no mark is needed.
    assert_eq!(
        t.format("action-about", Some(&args)),
        "حول \u{2068}Cinetake\u{2069}"
    );
    let mut args = FluentArgs::new();
    args.set("index", 2);
    assert_eq!(
        t.format("timeline-track", Some(&args)),
        "المسار \u{2068}2\u{2069}"
    );
    // Left-to-right languages keep their strings free of control characters.
    let mut args = FluentArgs::new();
    args.set("index", 2);
    assert_eq!(
        Translator::new(Language::German).format("timeline-track", Some(&args)),
        "Spur 2"
    );
}

#[test]
fn right_to_left_messages_starting_with_latin_get_a_leading_mark() {
    let rlm = '\u{200F}';
    assert_eq!(
        right_to_left_paragraph("Cinetake يحفظ المشروع".into()),
        format!("{rlm}Cinetake يحفظ المشروع")
    );
    assert_eq!(
        right_to_left_paragraph("SCORM 1.2: تصدير".into()),
        format!("{rlm}SCORM 1.2: تصدير")
    );
    // Already right-to-left, purely Latin or only an isolated Latin name: unchanged.
    for text in [
        "حفظ المشروع",
        "Ctrl+S",
        "MP4 (H.264)",
        "\u{2068}Cinetake\u{2069} يحفظ",
        "42 %",
        "",
    ] {
        assert_eq!(right_to_left_paragraph(text.into()), text, "{text:?}");
    }
}

#[test]
fn every_right_to_left_message_reads_as_a_right_to_left_paragraph() {
    // Messages with right-to-left letters must not start a left-to-right paragraph.
    for language in Language::ALL.into_iter().filter(|l| l.is_rtl()) {
        let t = Translator::new(language);
        for id in message_ids(language) {
            assert_right_to_left_paragraph(language, &id, &t.format(&id, None));
        }
    }
}

fn assert_right_to_left_paragraph(language: Language, id: &str, text: &str) {
    {
        // Rule P2: the first strong letter outside isolated placeables.
        let mut depth = 0usize;
        let first_strong = text.chars().find_map(|c| {
            use unicode_bidi::BidiClass::*;
            match unicode_bidi::bidi_class(c) {
                LRI | RLI | FSI => {
                    depth += 1;
                    None
                }
                PDI => {
                    depth = depth.saturating_sub(1);
                    None
                }
                L if depth == 0 => Some(false),
                R | AL if depth == 0 => Some(true),
                _ => None,
            }
        });
        let has_right_to_left = text.chars().any(|c| ('\u{0590}'..='\u{06FF}').contains(&c));
        if has_right_to_left {
            assert_eq!(
                first_strong,
                Some(true),
                "{}/{id}: {text:?}",
                language.code()
            );
        }
    }
}

#[test]
fn unknown_ids_fall_back_to_the_id() {
    let t = Translator::new(Language::German);
    assert_eq!(t.format("does-not-exist", None), "does-not-exist");
}

#[test]
fn locale_parsing() {
    assert_eq!(Language::from_locale("de-DE"), Some(Language::German));
    assert_eq!(
        Language::from_locale("ru_RU.UTF-8"),
        Some(Language::Russian)
    );
    assert_eq!(Language::from_locale("EN"), Some(Language::English));
    assert_eq!(Language::from_locale("fr-FR"), Some(Language::French));
    assert_eq!(
        Language::from_locale("pt_BR"),
        Some(Language::PortugueseBrazil)
    );
    assert_eq!(
        Language::from_locale("zh-Hans-CN"),
        Some(Language::ChineseSimplified)
    );
    assert_eq!(Language::from_locale("uk-UA"), Some(Language::Ukrainian));
    assert_eq!(Language::from_locale("ar-EG"), Some(Language::Arabic));
    assert_eq!(Language::from_locale("ar_SA.UTF-8"), Some(Language::Arabic));
    assert_eq!(Language::from_locale("he-IL"), Some(Language::Hebrew));
    assert_eq!(Language::from_locale("iw_IL"), Some(Language::Hebrew));
    assert_eq!(Language::from_locale("fa-IR"), Some(Language::Persian));
    assert_eq!(Language::from_locale("fa-AF"), Some(Language::Persian));
    assert_eq!(Language::from_locale("prs-AF"), Some(Language::Persian));
    assert_eq!(Language::from_locale("hi-IN"), Some(Language::Hindi));
    assert_eq!(Language::from_locale("ur-PK"), None);
    assert_eq!(Language::from_locale(""), None);
}

#[test]
fn global_switching_and_macro() {
    set_language(Language::German);
    assert_eq!(crate::tr!("action-undo"), "Rückgängig");
    assert_eq!(crate::tr!("timeline-track", index = 2), "Spur 2");
    set_language(Language::Russian);
    assert_eq!(crate::tr!("action-undo"), "Отменить");
    set_language(Language::English);
    assert_eq!(crate::tr!("action-undo"), "Undo");
}
