use super::fixture::*;
use super::held::*;
use super::*;

#[test]
fn scoped_factories_are_lazy_unique_and_share_only_the_actual_local_owner() {
    let fixture = Fixture::sharing();
    let (constructed, observations) = unbounded();
    let (dropped, drops) = unbounded();
    let worker = ScopedWorker::start_using(
        fixture.owner.clone(),
        Arc::new(|| {}),
        move |owner, key, capability| {
            let context = capability.for_source(&owner, &key).unwrap();
            Construction::send(&constructed, &owner, &key, &context);
            let mut evaluator = TestEval::new(context, 0.25);
            evaluator.drops = Some(dropped.clone());
            Ok(Box::new(evaluator))
        },
    )
    .unwrap();
    // No native owner may exist merely because a manifest admits metadata.
    assert!(observations.try_recv().is_err());
    let requests = fixture.requests(&fixture.owner, 10);
    worker.request_frame(&fixture.owner, &requests, 0).unwrap();
    for request in &requests {
        assert_eq!(ready(&worker, request), StereoPeak([0.25; 2]));
    }
    // Advancing every source proves the actor processed a second demand batch.
    let further = fixture.requests(&fixture.owner, 20);
    worker.request_frame(&fixture.owner, &further, 0).unwrap();
    for request in &further {
        assert_eq!(ready(&worker, request), StereoPeak([0.25; 2]));
    }
    let observed: Vec<_> = observations.try_iter().collect();
    assert_eq!(
        observed.len(),
        5,
        "exactly one factory per admitted demanded key"
    );
    let actor = observed[0].thread;
    assert_ne!(actor, std::thread::current().id());
    assert!(observed.iter().all(|event| event.thread == actor));
    let context = |index: usize| {
        let key = &requests[index].source().key;
        let matching: Vec<_> = observed.iter().filter(|event| &event.key == key).collect();
        assert_eq!(matching.len(), 1);
        assert!(Weak::ptr_eq(
            &matching[0].owner,
            &Arc::downgrade(&fixture.owner)
        ));
        matching[0].context.clone()
    };
    let composition = context(0);
    let root = context(1);
    let first = context(2);
    let second = context(3);
    let sibling = context(4);
    assert!(Weak::ptr_eq(
        &composition,
        &Arc::downgrade(fixture.owner.project())
    ));
    assert!(Weak::ptr_eq(&composition, &root));
    assert!(Weak::ptr_eq(&first, &second));
    assert!(!Weak::ptr_eq(&first, &sibling));
    assert!(!Weak::ptr_eq(&first, &root));
    finished(&worker);
    let owners: Vec<_> = drops.try_iter().collect();
    assert_eq!(owners.len(), 5);
    assert!(owners.iter().all(|thread| *thread == actor));
    assert!(
        first.upgrade().is_none(),
        "local context survived actor cleanup"
    );
    assert!(
        sibling.upgrade().is_none(),
        "sibling context survived actor cleanup"
    );
}
