use super::*;

#[test]
fn current_error_or_panic_keeps_prefix_and_never_retries_without_replacement() {
    for outcome in [Outcome::Error, Outcome::Panic] {
        let h = Harness::new(
            4,
            [(
                4,
                Plan::new([
                    Action::immediate(Outcome::Complete),
                    Action::immediate(outcome),
                ]),
            )],
            vec![],
        );
        let first_request = h.worker().request(time(20), 0);
        let prefix = h
            .observer
            .lookup_until(h.worker(), time(20), |v| matches!(v, Lookup::Ready(_)));
        let failing_request = h.worker().request(time(40), 0);
        let failed = h
            .observer
            .lookup_until(h.worker(), time(40), |v| matches!(v, Lookup::Failed(_)));
        let cached_after_failure = h
            .observer
            .lookup_until(h.worker(), time(20), |v| matches!(v, Lookup::Ready(_)));
        let newly_completed = h
            .observer
            .lookup_until(h.worker(), time(30), |v| match outcome {
                Outcome::Error => matches!(v, Lookup::Ready(_)),
                _ => matches!(v, Lookup::Failed(_)),
            });
        let prefix_count = h
            .observer
            .completed_until(h.worker(), if outcome == Outcome::Error { 30 } else { 20 });
        let mut requests_ok = true;
        for count in [30, 21, 20, 100, 40] {
            requests_ok &= h.worker().request(time(count), 0).is_ok();
        }
        // A bounded absence observation supplements the final joined event list.
        // It does not prove that an idle native thread uses zero CPU.
        let no_retry = h
            .observer
            .no_extra_creation_for(Duration::from_millis(150), 1);
        let still_failed = h
            .observer
            .lookup_until(h.worker(), time(40), |v| matches!(v, Lookup::Failed(_)));
        let replace = h.worker().replace(project(5));
        let replacement_request = h.worker().request(time(30), 0);
        let recovered = h
            .observer
            .lookup_until(h.worker(), time(30), |v| matches!(v, Lookup::Ready(_)));
        let (events, timed_out, max_active) = h.finish();

        assert!(!timed_out && no_retry);
        assert!(first_request.is_ok() && failing_request.is_ok() && requests_ok);
        assert!(replace.is_ok() && replacement_request.is_ok());
        let error = match outcome {
            Outcome::Error => WorkerError::Level(LevelError::NonFiniteSamples),
            Outcome::Panic => WorkerError::WorkerFailed,
            Outcome::Complete => unreachable!(),
        };
        assert_eq!(failed, Lookup::Failed(error.clone()));
        assert_eq!(still_failed, Lookup::Failed(error));
        assert_eq!(prefix, Lookup::Ready(peak(4, 20)));
        assert_eq!(cached_after_failure, prefix);
        if outcome == Outcome::Error {
            assert_eq!(prefix_count, 30);
            assert_eq!(newly_completed, Lookup::Ready(peak(4, 30)));
        } else {
            assert_eq!(prefix_count, 20);
            assert_eq!(newly_completed, Lookup::Failed(WorkerError::WorkerFailed));
        }
        assert_eq!(recovered, Lookup::Ready(peak(5, 30)));
        assert_eq!(max_active, 1);
        let born: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                Event::Created(id, thread) => Some((*id, *thread)),
                _ => None,
            })
            .collect();
        assert_eq!(born.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [4, 5]);
        assert_eq!(born[0].1, born[1].1);
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Entered(4, _, _)))
                .count(),
            2
        );
    }
}
