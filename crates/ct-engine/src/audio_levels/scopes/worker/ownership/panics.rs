use super::fixture::*;
use super::held::*;
use super::*;

#[test]
fn scoped_repaint_panics_cannot_kill_the_actor_or_native_cleanup() {
    let fixture = Fixture::one_nested();
    let (painted, paints) = unbounded();
    let (constructed, constructions) = unbounded();
    let (dropped, drops) = unbounded();
    let worker = ScopedWorker::start_using(
        fixture.owner.clone(),
        Arc::new(move || {
            let _ = painted.send(std::thread::current().id());
            panic!("intentional repaint panic");
        }),
        move |owner, key, capability| {
            let context = capability.for_source(&owner, &key).unwrap();
            Construction::send(&constructed, &owner, &key, &context);
            let mut evaluator = TestEval::new(context, 0.5);
            evaluator.drops = Some(dropped.clone());
            Ok(Box::new(evaluator))
        },
    )
    .unwrap();
    let first = fixture.requests(&fixture.owner, 10);
    worker.request_frame(&fixture.owner, &first, 0).unwrap();
    assert_eq!(ready(&worker, &first[0]), StereoPeak([0.5; 2]));
    let factory = constructions.recv_timeout(WAIT).unwrap();
    assert_eq!(paints.recv_timeout(WAIT).unwrap(), factory.thread);
    let next = fixture.requests(&fixture.owner, 20);
    worker.request_frame(&fixture.owner, &next, 0).unwrap();
    assert_eq!(ready(&worker, &next[0]), StereoPeak([0.5; 2]));
    assert_eq!(paints.recv_timeout(WAIT).unwrap(), factory.thread);
    finished(&worker);
    assert_eq!(drops.recv_timeout(WAIT).unwrap(), factory.thread);
    assert!(factory.context.upgrade().is_none());
}

#[test]
fn scoped_active_panic_drops_native_state_before_global_failure_and_requires_retry() {
    let fixture = Fixture::one_nested();
    let (destroy, held_destroy) = gate();
    let mut held_destroy = Some(held_destroy);
    let (constructed, constructions) = unbounded();
    let worker = ScopedWorker::start_using(
        fixture.owner.clone(),
        Arc::new(|| {}),
        move |owner, key, capability| {
            let context = capability.for_source(&owner, &key).unwrap();
            Construction::send(&constructed, &owner, &key, &context);
            let mut evaluator = TestEval::new(context, 0.75);
            if let Some(held) = held_destroy.take() {
                evaluator.value = 0.25;
                evaluator.steps = [
                    Step::success(),
                    Step {
                        held: None,
                        outcome: Outcome::Panic,
                    },
                ]
                .into();
                evaluator.drop_held = Some(held);
            }
            Ok(Box::new(evaluator))
        },
    )
    .unwrap();
    let prefix = fixture.requests(&fixture.owner, 10);
    worker.request_frame(&fixture.owner, &prefix, 0).unwrap();
    assert_eq!(ready(&worker, &prefix[0]), StereoPeak([0.25; 2]));
    let old = constructions.recv_timeout(WAIT).unwrap();
    let future = fixture.requests(&fixture.owner, 20);
    worker.request_frame(&fixture.owner, &future, 0).unwrap();
    assert_eq!(destroy.entered(), old.thread);
    assert!(
        worker.shared.state.try_lock().is_ok(),
        "unwinding native Drop held the mailbox"
    );
    assert!(matches!(worker.lookup(&future[0]), ScopedLookup::Pending));
    assert_eq!(ready(&worker, &prefix[0]), StereoPeak([0.25; 2]));
    destroy.open();
    let failure = ScopedWorkerError::Worker(WorkerError::WorkerFailed);
    until(
        || match worker.lookup(&future[0]) {
            ScopedLookup::Pending => false,
            ScopedLookup::Failed(error) => {
                assert_eq!(error, failure);
                true
            }
            ScopedLookup::Ready(value) => {
                panic!("panicked generation published future audio: {value:?}")
            }
        },
        "active panic never became a terminal generation failure",
    );
    assert!(old.context.upgrade().is_none());
    assert_eq!(ready(&worker, &prefix[0]), StereoPeak([0.25; 2]));
    worker.request_frame(&fixture.owner, &future, 0).unwrap();
    until(
        || match worker.lookup(&future[0]) {
            ScopedLookup::Pending => false,
            ScopedLookup::Failed(error) => {
                assert_eq!(error, failure);
                true
            }
            ScopedLookup::Ready(value) => {
                panic!("ordinary demand cleared terminal failure: {value:?}")
            }
        },
        "ordinary demand lost the terminal generation failure",
    );
    assert!(
        constructions.try_recv().is_err(),
        "ordinary demand retried a failed generation"
    );
    worker.replace(fixture.owner.clone()).unwrap();
    worker.request_frame(&fixture.owner, &future, 0).unwrap();
    assert_eq!(ready(&worker, &future[0]), StereoPeak([0.75; 2]));
    assert_eq!(constructions.recv_timeout(WAIT).unwrap().thread, old.thread);
    assert!(constructions.try_recv().is_err());
    finished(&worker);
}
