use super::*;
use std::collections::BTreeSet;

#[test]
fn interval_reservations_match_independent_integer_sets_and_upper_boundaries() {
    let mut ranges = Reservations::default();
    let mut set = BTreeSet::new();
    for value in [
        8,
        1,
        3,
        5,
        7,
        0,
        6,
        2,
        4,
        8,
        20,
        19,
        18,
        u64::MAX,
        u64::MAX - 2,
        u64::MAX - 1,
    ] {
        ranges.reserve(value);
        set.insert(value);
        for cursor in [
            0,
            1,
            4,
            7,
            8,
            17,
            18,
            19,
            20,
            u64::MAX - 3,
            u64::MAX - 2,
            u64::MAX - 1,
            u64::MAX,
        ] {
            let mut expected = cursor.checked_add(1).unwrap_or(1).max(1);
            while set.contains(&expected) {
                expected = expected.checked_add(1).unwrap_or(1);
            }
            assert_eq!(
                ranges.after(cursor),
                expected,
                "after {cursor}, inserted {value}"
            );
        }
    }
    assert_eq!(ranges.0, [(0, 8), (18, 20), (u64::MAX - 2, u64::MAX)]);
    let mut copy = ranges.clone();
    copy.reserve(9);
    assert_eq!(ranges.after(8), 9);
    assert_eq!(copy.after(8), 10);
}

#[test]
fn successful_reserve_only_edit_advances_content_and_keeps_independent_history_authority() {
    let mut editor = crate::Editor::new(crate::Project::default());
    let before = editor.project().clone();
    let first = editor
        .apply("reserve", |project| {
            Ok::<_, ()>(project.timeline.new_clip_id())
        })
        .unwrap();
    assert_ne!(editor.project(), &before);
    assert_eq!(editor.undo_id(), Some(1));
    assert!(
        editor
            .project()
            .timeline
            .issued_ids
            .0
            .iter()
            .any(|&(a, b)| a <= first.0 && first.0 <= b)
    );
    let after = editor.project().clone();
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(editor.redo());
    assert_eq!(editor.project(), &after);
    let second = editor
        .apply("reserve again", |project| {
            Ok::<_, ()>(project.timeline.new_clip_id())
        })
        .unwrap();
    assert_ne!(first, second);
    let json = editor.project().to_json(None).unwrap();
    assert!(!json.contains("issued_ids"));
    assert_eq!(
        crate::Project::from_json(&json, None).unwrap(),
        *editor.project()
    );
}
