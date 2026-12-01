//! Flag exact original words for manual review at an estimated seek location.

pub(super) fn is_candidate(language: &str, word: &str) -> bool {
    match language {
        "en" => word.eq_ignore_ascii_case("uh") || word.eq_ignore_ascii_case("um"),
        "de" => {
            // The word spans preserve the original bytes, including a combining
            // diaeresis between the first vowel and the last consonant.
            let suffix = word
                .strip_prefix(['ä', 'Ä'])
                .or_else(|| word.strip_prefix("a\u{308}"))
                .or_else(|| word.strip_prefix("A\u{308}"));
            suffix.is_some_and(|s| s.eq_ignore_ascii_case("h") || s.eq_ignore_ascii_case("hm"))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::is_candidate;

    #[test]
    fn possible_fillers_are_exact_language_specific_original_words() {
        for word in ["uh", "um", "UH", "Um"] {
            assert!(is_candidate("en", word));
            assert!(!is_candidate("de", word));
        }
        for word in ["äh", "ähm", "ÄH", "a\u{308}hm", "A\u{308}Hm"] {
            assert!(is_candidate("de", word));
            assert!(!is_candidate("en", word));
        }
        for word in [
            "", "umm", "uh-huh", "also", "somewhat", "so", "like", "ähmlich",
        ] {
            assert!(!is_candidate("en", word));
            assert!(!is_candidate("de", word));
        }
        assert!(!is_candidate("fr", "um"));
    }
}
