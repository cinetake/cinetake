use super::*;

#[test]
fn visible_sources_rotate_before_prefetch_and_removed_demand_keeps_its_cache() {
    let owner = manifest(&[PayloadMode::Peaks; 2], 500);
    let h = Harness::new(owner.clone(), true, None);
    h.worker
        .request_frame(
            &owner,
            &[request(&owner, 0, 300), request(&owner, 1, 1)],
            100,
        )
        .unwrap();
    let mut visible_order = Vec::new();
    let first_prefetch = loop {
        let visit = h.visit();
        assert!(visit.target - visit.from <= 100);
        if visit.target > [300, 1][visit.source] {
            break visit;
        }
        visible_order.push((visit.source, visit.target));
        visit.release();
    };
    let first_b = visible_order
        .iter()
        .position(|&(source, _)| source == 1)
        .unwrap();
    let last_a = visible_order
        .iter()
        .position(|&(source, count)| source == 0 && count == 300)
        .unwrap();
    assert!(
        first_b < last_a,
        "near source must finish before the distant visible horizon"
    );
    assert!(
        first_b <= 1,
        "round-robin cannot grant a second A visit before B"
    );
    assert_eq!(
        ready(|| h.worker.lookup(&request(&owner, 0, 300))),
        bucket(0, 300).envelope.peak()
    );
    assert_eq!(
        ready(|| h.worker.lookup(&request(&owner, 1, 1))),
        bucket(1, 1).envelope.peak()
    );

    // The entered prefetch visit may complete, but subsequent visits must honor
    // the new frame's visible demand and must not continue obsolete A prefetch.
    let before = if first_prefetch.source == 1 {
        first_prefetch.target
    } else {
        1
    };
    h.worker
        .request_frame(&owner, &[request(&owner, 1, 200)], 0)
        .unwrap();
    first_prefetch.release();
    let mut next = before;
    while next < 200 {
        let visit = h.visit();
        assert_eq!(visit.source, 1);
        assert_eq!(visit.from, next);
        assert!(visit.target - visit.from <= 100);
        next = visit.target;
        visit.release();
    }
    assert_eq!(
        ready(|| h.worker.lookup(&request(&owner, 1, 200))),
        bucket(1, 200).envelope.peak()
    );
    assert_eq!(
        ready(|| h.worker.lookup(&request(&owner, 0, 100))),
        bucket(0, 100).envelope.peak()
    );
    h.worker
        .request_frame(&owner, &[request(&owner, 0, 100)], 0)
        .unwrap();
    assert_eq!(
        ready(|| h.worker.lookup(&request(&owner, 0, 100))),
        bucket(0, 100).envelope.peak()
    );
    h.finish();
    assert_eq!(h.factories(), vec![1; 2]);
}

#[test]
fn failed_source_publishes_committed_tail_and_notifies_without_reaching_visible_target() {
    let owner = manifest(&[PayloadMode::Spectrum; 2], 129);
    let h = Harness::new(owner.clone(), true, Some((0, 65)));
    h.worker
        .request_frame(&owner, &[request(&owner, 0, 63)], 0)
        .unwrap();
    let first = h.visit();
    assert_eq!((first.source, first.target), (0, 63));
    first.release();
    assert!(ready(|| h.worker.lookup_window(&request(&owner, 0, 63))) == window(0, 63));
    h.repaints
        .recv_timeout(Duration::from_secs(5))
        .expect("first visible completion repaints");
    while h.repaints.try_recv().is_ok() {}

    h.worker
        .request_frame(&owner, &[request(&owner, 0, 100)], 0)
        .unwrap();
    let failing = h.visit();
    assert_eq!((failing.source, failing.from, failing.target), (0, 63, 100));
    // Entering the next visit proves all notification work from the previous
    // visit has returned. Only a new failure notification can satisfy the wait.
    while h.repaints.try_recv().is_ok() {}
    failing.release();
    let failure =
        ScopedWorkerError::Execution(ExecutionError::Analysis(LevelError::NonFiniteSamples));
    assert_eq!(
        settled(|| h.worker.lookup_spectrum(&request(&owner, 0, 66))),
        ScopedLookup::Failed(failure.clone())
    );
    h.repaints
        .recv_timeout(Duration::from_secs(5))
        .expect("failure before visible completion must repaint");
    let prefix = ready(|| h.worker.lookup_spectrum(&request(&owner, 0, 65)));
    assert!(prefix.window == window(0, 65));
    assert_eq!(prefix.bands, Some(bucket(0, 65).bands));
    assert_eq!(
        ready(|| h.worker.lookup(&request(&owner, 0, 63))),
        bucket(0, 63).envelope.peak()
    );

    h.worker
        .request_frame(
            &owner,
            &[request(&owner, 0, 100), request(&owner, 1, 100)],
            0,
        )
        .unwrap();
    let sibling = h.visit();
    assert_eq!((sibling.source, sibling.target), (1, 100));
    sibling.release();
    assert!(ready(|| h.worker.lookup_window(&request(&owner, 1, 100))) == window(1, 100));
    assert_eq!(
        settled(|| h.worker.lookup(&request(&owner, 0, 100))),
        ScopedLookup::Failed(failure)
    );
    h.finish();
    assert_eq!(
        h.factories(),
        vec![1; 2],
        "a failed source never retries without replacement"
    );
}
