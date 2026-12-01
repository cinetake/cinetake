use super::*;
use ct_model::{Clip, ClipSource, Group, Time};

fn group_with_text(text: String) -> Project {
    let mut child = Timeline::with_tracks(1);
    child
        .captions
        .add(Time::ZERO, Time::from_seconds(1.0), text);
    let mut root = Project::default();
    root.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(1.0)),
            ),
        )
        .unwrap();
    root
}

#[test]
fn discard_serializer_counts_literal_escaping_and_exact_boundary_without_output() {
    #[derive(Serialize)]
    struct Data<'a> {
        text: &'a str,
        keys: [u8; 3],
    }
    let data = Data {
        text: "a\nb",
        keys: [1, 2, 3],
    };
    let expected = br#"{"text":"a\nb","keys":[1,2,3]}"#.len() as u64;
    assert_eq!(bytes(&data, expected), Ok(expected));
    assert_eq!(bytes(&data, expected - 1), Err(()));
    assert_eq!(bytes(&"", 2), Ok(2));
    assert_eq!(bytes(&"", 1), Err(()));
}

#[test]
fn counter_refusal_and_overflow_do_not_change_completed_count() {
    let mut sink = Counter { count: 2, limit: 5 };
    assert_eq!(sink.write(b"abc").unwrap(), 3);
    assert!(sink.write(b"x").is_err());
    assert_eq!(sink.count, 5);
    let mut sink = Counter {
        count: u64::MAX,
        limit: u64::MAX,
    };
    assert!(sink.write(b"x").is_err());
    assert_eq!(sink.count, u64::MAX);
}

#[test]
fn snapshot_measure_includes_nested_payload_and_rejects_oversized_root() {
    let small = group_with_text("x".into());
    let large = group_with_text("x".repeat(4097));
    let a = measure(&small, &small.timeline).unwrap();
    let b = measure(&large, &large.timeline).unwrap();
    assert_eq!(b.root - a.root, 4096);
    assert_eq!(b.local - a.local, 4096);
    let huge = group_with_text("x".repeat(MAX_SNAPSHOT_BYTES as usize));
    assert!(
        measure(&huge, &small.timeline).is_err(),
        "root history cost includes unfocused payload"
    );
}

#[test]
fn initial_admission_has_exact_count_work_and_overflow_boundaries() {
    let charge = Charge { root: 1, local: 1 };
    assert!(charge.admit(super::super::MAX_MARKED));
    assert!(!charge.admit(0));
    assert!(!charge.admit(super::super::MAX_MARKED + 1));
    let edge = Charge {
        root: MAX_WORK_BYTES / ROOT_WEIGHT - 2,
        local: 1,
    };
    assert!(edge.admit(1));
    assert!(
        !Charge {
            root: edge.root + 1,
            ..edge
        }
        .admit(1)
    );
    assert!(
        !Charge {
            root: u64::MAX,
            local: 1
        }
        .admit(1)
    );
    assert!(
        !Charge {
            root: 1,
            local: u64::MAX
        }
        .admit(1)
    );
}

#[test]
fn repeated_steps_charge_actual_growth_and_failed_charge_preserves_budget() {
    let small = group_with_text("x".into());
    let grown = group_with_text("x".repeat(4097));
    let small_bytes = serde_json::to_vec(&small.timeline).unwrap().len() as u64;
    let mut budget = Budget {
        remaining: 2 * STEP_WEIGHT * small_bytes,
    };
    budget.charge(&small.timeline).unwrap();
    assert_eq!(budget.remaining, STEP_WEIGHT * small_bytes);
    assert!(budget.charge(&grown.timeline).is_err());
    assert_eq!(
        budget.remaining,
        STEP_WEIGHT * small_bytes,
        "rejection is atomic"
    );
    budget.charge(&small.timeline).unwrap();
    assert_eq!(budget.remaining, 0);
    assert!(budget.charge(&small.timeline).is_err());
}

#[test]
fn focused_estimate_reserves_root_once_but_uses_local_steps() {
    let root = group_with_text("x".repeat(500_000));
    let local = Timeline::with_tracks(1);
    let charge = measure(&root, &local).unwrap();
    assert!(charge.admit(super::super::MAX_MARKED));
    let mut budget = Budget::new(charge);
    assert_eq!(budget.remaining, MAX_WORK_BYTES - ROOT_WEIGHT * charge.root);
    budget.charge(&local).unwrap();
    assert_eq!(
        budget.remaining,
        MAX_WORK_BYTES - ROOT_WEIGHT * charge.root - STEP_WEIGHT * charge.local
    );
}
