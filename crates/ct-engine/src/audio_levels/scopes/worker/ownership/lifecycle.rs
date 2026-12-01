use super::fixture::*;
use super::held::*;
use super::*;

#[test]
fn scoped_replacement_coalesces_while_native_evaluation_and_drop_are_held() {
    let fixture = Fixture::one_nested();
    let second = manifest(fixture.owner.project().clone());
    let third = manifest(fixture.owner.project().clone());
    let (evaluate, held_evaluate) = gate();
    let (destroy, held_destroy) = gate();
    let (constructed, observations) = unbounded();
    let mut holds = Some((held_evaluate, held_destroy));
    let mut previous: Option<Weak<Project>> = None;
    let worker = ScopedWorker::start_using(
        fixture.owner.clone(),
        Arc::new(|| {}),
        move |owner, key, capability| {
            if let Some(context) = &previous {
                assert!(
                    context.upgrade().is_none(),
                    "new factory preceded old local-context destruction"
                );
            }
            let context = capability.for_source(&owner, &key).unwrap();
            Construction::send(&constructed, &owner, &key, &context);
            let mut evaluator = TestEval::new(context.clone(), 0.75);
            if let Some((evaluate, destroy)) = holds.take() {
                evaluator.value = 0.25;
                evaluator.steps = [Step::success(), Step::held(evaluate, Outcome::Success)].into();
                evaluator.drop_held = Some(destroy);
                previous = Some(Arc::downgrade(&context));
            }
            Ok(Box::new(evaluator))
        },
    )
    .unwrap();
    let first = fixture.requests(&fixture.owner, 10);
    worker.request_frame(&fixture.owner, &first, 0).unwrap();
    assert_eq!(ready(&worker, &first[0]), StereoPeak([0.25; 2]));
    let old = observations.recv_timeout(WAIT).unwrap();
    let next = fixture.requests(&fixture.owner, 20);
    worker.request_frame(&fixture.owner, &next, 0).unwrap();
    let actor = evaluate.entered();
    assert_eq!(actor, old.thread);
    worker.replace(second).unwrap();
    worker.replace(third.clone()).unwrap();
    let latest = fixture.requests(&third, 20);
    worker.request_frame(&third, &latest, 0).unwrap();
    {
        let state = worker.shared.lock();
        let retired = state
            .retired
            .as_ref()
            .expect("populated old mirrors must retire on the actor");
        assert_eq!(
            retired
                .iter()
                .flatten()
                .map(|view| view.completed)
                .sum::<usize>(),
            10
        );
        assert!(state.views.iter().all(Option::is_none));
    }
    assert!(observations.try_recv().is_err());
    evaluate.open();
    assert_eq!(destroy.entered(), actor);
    assert!(
        worker.shared.state.try_lock().is_ok(),
        "native Drop held the UI mailbox"
    );
    assert!(matches!(worker.lookup(&latest[0]), ScopedLookup::Pending));
    worker.request_frame(&third, &latest, 0).unwrap();
    assert!(
        observations.try_recv().is_err(),
        "replacement factory ran while old native Drop was held"
    );
    destroy.open();
    assert_eq!(ready(&worker, &latest[0]), StereoPeak([0.75; 2]));
    let new = observations.recv_timeout(WAIT).unwrap();
    assert!(Weak::ptr_eq(&new.owner, &Arc::downgrade(&third)));
    assert_eq!(new.thread, actor);
    assert!(
        observations.try_recv().is_err(),
        "superseded pending manifest was constructed"
    );
    assert!(old.context.upgrade().is_none());
    finished(&worker);
}

fn retry_suppresses(outcome: Outcome) {
    let fixture = Fixture::one_nested();
    let (old, old_hold) = gate();
    let (new, new_hold) = gate();
    let mut holds: VecDeque<_> = [
        (old_hold, outcome, 0.25),
        (new_hold, Outcome::Success, 0.75),
    ]
    .into();
    let (constructed, observations) = unbounded();
    let worker = ScopedWorker::start_using(
        fixture.owner.clone(),
        Arc::new(|| {}),
        move |owner, key, capability| {
            let context = capability.for_source(&owner, &key).unwrap();
            Construction::send(&constructed, &owner, &key, &context);
            let (held, outcome, value) = holds.pop_front().expect("unexpected implicit retry");
            let mut evaluator = TestEval::new(context, value);
            evaluator.steps.push_back(Step::held(held, outcome));
            Ok(Box::new(evaluator))
        },
    )
    .unwrap();
    let requests = fixture.requests(&fixture.owner, 10);
    worker.request_frame(&fixture.owner, &requests, 0).unwrap();
    let actor = old.entered();
    worker.replace(fixture.owner.clone()).unwrap();
    worker.request_frame(&fixture.owner, &requests, 0).unwrap();
    old.open();
    assert_eq!(new.entered(), actor, "retry must keep the single actor");
    // Same public manifest identity must not authorize an old private generation.
    assert!(matches!(worker.lookup(&requests[0]), ScopedLookup::Pending));
    {
        let state = worker.shared.lock();
        assert!(state.failure.is_none());
        assert!(state.failures.iter().all(Option::is_none));
        assert!(state.views.iter().flatten().all(|view| view.completed == 0));
    }
    new.open();
    assert_eq!(ready(&worker, &requests[0]), StereoPeak([0.75; 2]));
    assert_eq!(observations.try_iter().count(), 2);
    finished(&worker);
}

#[test]
fn scoped_same_manifest_retry_suppresses_late_success() {
    retry_suppresses(Outcome::Success);
}

#[test]
fn scoped_same_manifest_retry_suppresses_late_error() {
    retry_suppresses(Outcome::Error);
}

#[test]
fn scoped_same_manifest_retry_suppresses_late_panic() {
    retry_suppresses(Outcome::Panic);
}

#[test]
fn scoped_public_drop_detaches_while_native_work_is_held() {
    let fixture = Fixture::one_nested();
    let (release, held) = gate();
    let mut held = Some(held);
    let (dropped, drops) = bounded(1);
    let worker = ScopedWorker::start_using(
        fixture.owner.clone(),
        Arc::new(|| {}),
        move |owner, key, capability| {
            let context = capability.for_source(&owner, &key).unwrap();
            let mut evaluator = TestEval::new(context, 0.5);
            evaluator
                .steps
                .push_back(Step::held(held.take().unwrap(), Outcome::Success));
            evaluator.drops = Some(dropped.clone());
            Ok(Box::new(evaluator))
        },
    )
    .unwrap();
    let requests = fixture.requests(&fixture.owner, 10);
    worker.request_frame(&fixture.owner, &requests, 0).unwrap();
    let actor = release.entered();
    let shared = worker.shared.clone();
    // A separate thread and handshake prove return before release, without a
    // timing threshold or an assertion that scheduler latency is negligible.
    let (returned, observed) = bounded(1);
    let dropper = std::thread::spawn(move || {
        drop(worker);
        let _ = returned.send(());
    });
    observed
        .recv_timeout(WAIT)
        .expect("public Drop joined a held native operation");
    assert!(
        drops.try_recv().is_err(),
        "native evaluator was destroyed before its held call returned"
    );
    release.open();
    dropper.join().unwrap();
    assert_eq!(drops.recv_timeout(WAIT).unwrap(), actor);
    until(
        || shared.ended.load(Ordering::Acquire),
        "detached actor did not finish cleanup",
    );
}
