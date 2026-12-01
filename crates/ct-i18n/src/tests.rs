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
    assert_eq!(Language::from_locale("ar-EG"), None);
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
