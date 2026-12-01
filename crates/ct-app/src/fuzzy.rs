//! Small fuzzy matcher used by the command palette.

/// Scores how well `query` matches `text` as a case-insensitive subsequence.
///
/// Returns `None` when the query characters do not all appear in order. Higher scores
/// are better: matches at word starts and consecutive matches earn bonuses, gaps and
/// long texts cost a little.
pub fn score(query: &str, text: &str) -> Option<i32> {
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if query.is_empty() {
        return Some(0);
    }
    let text: Vec<char> = text.chars().collect();
    let lower: Vec<char> = text
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();

    let mut total = 0;
    let mut qi = 0;
    let mut last_match: Option<usize> = None;
    for (ti, &c) in lower.iter().enumerate() {
        if qi == query.len() {
            break;
        }
        if c != query[qi] {
            continue;
        }
        let word_start = ti == 0 || !text[ti - 1].is_alphanumeric();
        let mut s = 10;
        if word_start {
            s += 15;
        }
        match last_match {
            Some(prev) if prev + 1 == ti => s += 20,
            Some(prev) => s -= ((ti - prev - 1) as i32).min(10),
            None => s -= (ti as i32).min(10),
        }
        total += s;
        last_match = Some(ti);
        qi += 1;
    }
    if qi < query.len() {
        return None;
    }
    Some(total - (text.len() as i32) / 8)
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn empty_query_matches_everything() {
        assert_eq!(score("", "anything"), Some(0));
        assert_eq!(score("   ", "anything"), Some(0));
    }

    #[test]
    fn non_subsequence_does_not_match() {
        assert_eq!(score("xyz", "Save Project"), None);
        assert_eq!(score("ps", "Split"), None);
    }

    #[test]
    fn case_insensitive_and_unicode() {
        assert!(score("SAVE", "save project").is_some());
        assert!(score("спис", "Список").is_some());
        assert!(score("über", "Über Cinetake").is_some());
    }

    #[test]
    fn word_starts_beat_inner_matches() {
        let word_starts = score("tl", "Toggle Light").unwrap();
        let inner = score("tl", "Subtitle").unwrap();
        assert!(word_starts > inner, "{word_starts} vs {inner}");
    }

    #[test]
    fn consecutive_matches_beat_scattered() {
        let consecutive = score("exp", "Export").unwrap();
        let scattered = score("exp", "Extra panel").unwrap();
        assert!(consecutive > scattered);
    }

    #[test]
    fn shorter_text_wins_ties() {
        let short = score("save", "Save Project").unwrap();
        let long = score("save", "Save Project As With A Very Long Suffix").unwrap();
        assert!(short > long);
    }
}
