use super::*;
use std::sync::atomic::AtomicUsize;

#[test]
fn launch_failure_does_not_construct_an_evaluator() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let result = LevelWorker::start_using(
        Arc::new(Project::default()),
        80,
        Arc::new(|| {}),
        move |_, _| {
            seen.fetch_add(1, Ordering::SeqCst);
            Err(LevelError::NonFiniteSamples)
        },
        |_work| Err(std::io::Error::other("controlled launch failure")),
    );
    assert!(
        matches!(result, Err(WorkerError::Spawn(ref text)) if text == "controlled launch failure")
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn unsupported_budget_is_rejected_before_launching_or_constructing() {
    let result = LevelWorker::start_using(
        Arc::new(Project::default()),
        MAX_BUCKETS + 1,
        Arc::new(|| {}),
        |_, _| panic!("invalid budget reached the factory"),
        |_work| panic!("invalid budget reached the launcher"),
    );
    assert!(matches!(
        result,
        Err(WorkerError::Level(LevelError::InvalidBudget))
    ));
}
