//! Boundary oracles for selection-only suggestion navigation.
use super::*;

fn t(milliseconds: i64) -> Time {
    Time::from_millis(milliseconds)
}

fn ranges() -> [Range<Time>; 3] {
    [t(10)..t(20), t(20)..t(30), t(40)..t(70)]
}

#[test]
fn empty_results_have_no_selection_or_navigation_target() {
    for selection in [None, Some((t(0), t(0))), Some((t(10), t(20)))] {
        assert_eq!(selected(&[], selection), None);
        for direction in [Direction::Previous, Direction::Next] {
            assert_eq!(index(&[], selection, direction), None);
        }
    }
}

#[test]
fn only_both_exact_endpoints_identify_a_current_result() {
    let ranges = ranges();
    for (expected, range) in ranges.iter().enumerate() {
        assert_eq!(
            selected(&ranges, Some((range.start, range.end))),
            Some(expected)
        );
    }
    for selection in [
        None,
        Some((t(10), t(19))), // Correct start, wrong end.
        Some((t(11), t(20))), // Correct end, wrong start.
        Some((t(20), t(10))), // Reversed endpoints.
        Some((t(10), t(30))), // Spans adjacent candidates.
        Some((t(20), t(20))), // Shared boundary is not either candidate.
        Some((t(35), t(39))), // Gap between suggestions.
        Some((t(-20), t(-10))),
        Some((t(100), t(110))),
    ] {
        assert_eq!(
            selected(&ranges, selection),
            None,
            "selection {selection:?}"
        );
        assert_eq!(
            index(&ranges, selection, Direction::Next),
            Some(0),
            "selection {selection:?}"
        );
        assert_eq!(
            index(&ranges, selection, Direction::Previous),
            None,
            "selection {selection:?}"
        );
    }
}

#[test]
fn a_single_result_can_be_entered_but_never_wrapped() {
    let ranges = [t(10)..t(20)];
    assert_eq!(index(&ranges, None, Direction::Next), Some(0));
    assert_eq!(index(&ranges, None, Direction::Previous), None);
    let selection = Some((t(10), t(20)));
    assert_eq!(selected(&ranges, selection), Some(0));
    assert_eq!(index(&ranges, selection, Direction::Previous), None);
    assert_eq!(index(&ranges, selection, Direction::Next), None);
}

#[test]
fn adjacent_targets_follow_list_order_and_stop_at_both_edges() {
    let ranges = ranges();
    let expected_previous = [None, Some(0), Some(1)];
    let expected_next = [Some(1), Some(2), None];
    for (current, range) in ranges.iter().enumerate() {
        let selection = Some((range.start, range.end));
        assert_eq!(
            index(&ranges, selection, Direction::Previous),
            expected_previous[current]
        );
        assert_eq!(
            index(&ranges, selection, Direction::Next),
            expected_next[current]
        );
    }
}

#[test]
fn navigation_walk_visits_each_result_once_in_each_direction() {
    let ranges: Vec<_> = (0..64).map(|i| t(i * 30)..t(i * 30 + 10)).collect();
    let mut selection = None;
    let mut forward = Vec::new();
    // One extra attempt must reach None, so a wrap cannot make this test hang.
    for _ in 0..=ranges.len() {
        let Some(next) = index(&ranges, selection, Direction::Next) else {
            break;
        };
        forward.push(next);
        let range = &ranges[next];
        selection = Some((range.start, range.end));
    }
    assert_eq!(forward, (0..64).collect::<Vec<_>>());
    assert_eq!(index(&ranges, selection, Direction::Next), None);
    let mut backward = vec![63];
    for _ in 0..=ranges.len() {
        let Some(previous) = index(&ranges, selection, Direction::Previous) else {
            break;
        };
        backward.push(previous);
        let range = &ranges[previous];
        selection = Some((range.start, range.end));
    }
    assert_eq!(backward, (0..64).rev().collect::<Vec<_>>());
    assert_eq!(index(&ranges, selection, Direction::Previous), None);
}
