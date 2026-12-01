use super::*;

#[test]
fn native_manifest_replacement_changes_one_source_without_reusing_old_or_sibling_pages() {
    let fixture = Fixture::new(3);
    let file = fixture.project().media[0].path.clone();
    let mut case = case(&fixture, [PayloadMode::Spectrum; 2], true);
    let first = case.manifest(240);
    let expected_first = case.references([220, 80]);
    let requests = [
        case.request(&first, 0, Time::from_millis(1_700)),
        case.request(&first, 1, Time::from_millis(1_700)),
    ];
    let running = Running::new(first.clone());
    running
        .worker()
        .request_frame(&first, &requests, 0)
        .unwrap();
    for index in 0..2 {
        assert_ready(
            &running,
            &requests[index],
            PayloadMode::Spectrum,
            expected_first[index].last().unwrap(),
        );
    }

    case.change_first_gain(0.125);
    let second = case.manifest(240);
    assert_eq!(
        first.sources(),
        second.sources(),
        "replacement preserves IDs, payloads and budgets"
    );
    let expected_second = case.references([220, 80]);
    assert!(
        (expected_first[0][219].window[99].peak().0[0]
            - expected_second[0][219].window[99].peak().0[0])
            .abs()
            > 0.001,
        "replacement must change real selected audio"
    );
    oracle::assert_snapshot(
        &expected_second[1][79],
        &expected_first[1][79],
        "unchanged sibling reference",
    );
    running.worker().replace(second.clone()).unwrap();
    for request in &requests {
        assert!(
            matches!(
                running.settled(|| running.worker().lookup_spectrum(request)),
                ScopedLookup::Failed(_)
            ),
            "old manifest cannot read replacement pages"
        );
    }
    let next = [
        case.request(&second, 0, Time::from_millis(1_700)),
        case.request(&second, 1, Time::from_millis(1_700)),
    ];
    for index in 0..2 {
        match running.worker().lookup_spectrum(&next[index]) {
            ScopedLookup::Ready(snapshot) => oracle::assert_snapshot(
                &snapshot,
                expected_second[index].last().unwrap(),
                "no immediate old generation result",
            ),
            ScopedLookup::Pending => {}
            ScopedLookup::Failed(error) => panic!("replacement unexpectedly failed: {error:?}"),
        }
    }
    running.worker().request_frame(&second, &next, 0).unwrap();
    assert!(
        running.worker().request_frame(&first, &[], 0).is_err(),
        "stale empty frames must not clear new demands"
    );
    for index in 0..2 {
        assert_ready(
            &running,
            &next[index],
            PayloadMode::Spectrum,
            expected_second[index].last().unwrap(),
        );
    }

    // Metadata can be refreshed without changing the Project Arc or payload set.
    let third = case.manifest(240);
    assert!(Arc::ptr_eq(second.project(), third.project()));
    running.worker().replace(third.clone()).unwrap();
    assert!(matches!(
        running.settled(|| running.worker().lookup(&next[0])),
        ScopedLookup::Failed(_)
    ));
    let refreshed = [
        case.request(&third, 0, Time::from_millis(1_700)),
        case.request(&third, 1, Time::from_millis(1_700)),
    ];
    running
        .worker()
        .request_frame(&third, &refreshed, 0)
        .unwrap();
    for index in 0..2 {
        assert_ready(
            &running,
            &refreshed[index],
            PayloadMode::Spectrum,
            expected_second[index].last().unwrap(),
        );
    }
    running.finish();
    cleanup(fixture, &file);
}
