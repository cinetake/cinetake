use super::*;
use crate::finish_trace::{Identity, Phase};
use std::cell::RefCell;

mod fixture;

#[derive(Debug, Clone, Copy)]
enum Observation {
    Stage(Event),
    Audio(Summary),
}

#[test]
fn completed_source_summary_includes_the_final_callback_and_queue_loss() {
    for role in [Source::Microphone, Source::SystemAudio] {
        let events = RefCell::new(Vec::new());
        let trace = Trace::new(Identity::new(Kind::Stop), |event| {
            events.borrow_mut().push(Observation::Stage(event));
        });
        let mut source = Some(fixture::Capture::new(48_000));
        trace.close_audio(&mut source, role, fixture::Capture::diagnostics, |event| {
            events.borrow_mut().push(Observation::Audio(event));
        });
        assert!(source.is_none());
        let events = events.into_inner();
        let [
            Observation::Stage(begin),
            Observation::Stage(returned),
            Observation::Audio(summary),
        ] = events.as_slice()
        else {
            panic!("source close must precede its one completed summary: {events:?}");
        };
        assert_eq!((begin.stage, begin.phase), (role.stage(), Phase::Begin));
        assert_eq!(
            (returned.stage, returned.phase),
            (role.stage(), Phase::Returned)
        );
        assert_eq!(
            (summary.pid, summary.operation, summary.kind),
            (begin.pid, begin.operation, begin.kind)
        );
        assert_eq!(summary.source, role);
        assert_eq!(
            summary.counters,
            AudioSnapshot {
                sample_rate: 48_000,
                callbacks: 2,
                callback_frames: 12,
                queue_dropped_frames: 3,
                provisional_origins: 1,
                chain_starts: 1,
                chain_restarts: 1,
            }
        );
    }
}

#[test]
fn source_roles_and_explicit_operation_survive_later_failure_without_duplicates() {
    for kind in [Kind::Stop, Kind::Discard, Kind::Drop] {
        let identity = Identity::new(kind);
        let stages = RefCell::new(Vec::new());
        let summaries = RefCell::new(Vec::new());
        let trace = Trace::new(identity, |event| stages.borrow_mut().push(event));
        let mut mic = Some(fixture::Capture::new(44_100));
        let mut system = Some(fixture::Capture::new(48_000));
        trace.close_audio(
            &mut mic,
            Source::Microphone,
            fixture::Capture::diagnostics,
            |event| summaries.borrow_mut().push(event),
        );
        trace.close_audio(
            &mut system,
            Source::SystemAudio,
            fixture::Capture::diagnostics,
            |event| summaries.borrow_mut().push(event),
        );
        let failed = trace.step(Stage::EncoderJoin, || Err::<(), _>("owned later failure"));
        // Recorder retains this identity on fallback Drop. Source slots are
        // already empty, so the same close helper cannot summarize them twice.
        let fallback = Trace::new(identity, |event| stages.borrow_mut().push(event));
        fallback.step(Stage::DropShutdown, || {
            fallback.close_audio(
                &mut mic,
                Source::Microphone,
                fixture::Capture::diagnostics,
                |event| summaries.borrow_mut().push(event),
            );
            fallback.close_audio(
                &mut system,
                Source::SystemAudio,
                fixture::Capture::diagnostics,
                |event| summaries.borrow_mut().push(event),
            );
        });
        assert_eq!(failed, Err("owned later failure"));
        let summaries = summaries.into_inner();
        assert_eq!(summaries.len(), 2);
        assert_eq!(
            (summaries[0].source, summaries[0].counters.sample_rate),
            (Source::Microphone, 44_100)
        );
        assert_eq!(
            (summaries[1].source, summaries[1].counters.sample_rate),
            (Source::SystemAudio, 48_000)
        );
        for summary in &summaries {
            assert_eq!(
                (summary.pid, summary.operation, summary.kind),
                (identity.pid, identity.operation, kind)
            );
        }
        assert!(
            stages
                .into_inner()
                .iter()
                .all(|stage| stage.operation == identity.operation && stage.kind == kind)
        );
    }
}

#[test]
fn missing_source_keeps_stage_events_without_observing_or_summarizing() {
    let events = RefCell::new(Vec::new());
    let trace = Trace::new(Identity::new(Kind::Stop), |event| {
        events.borrow_mut().push(event)
    });
    let mut source = None::<fixture::Capture>;
    trace.close_audio(
        &mut source,
        Source::Microphone,
        |_| panic!("missing source has no counters"),
        |_| panic!("missing source has no summary"),
    );
    let events = events.into_inner();
    assert_eq!(events.len(), 2);
    assert_eq!(
        (events[0].stage, events[0].phase),
        (Stage::Microphone, Phase::Begin)
    );
    assert_eq!(
        (events[1].stage, events[1].phase),
        (Stage::Microphone, Phase::Returned)
    );
}

#[test]
fn source_close_panic_propagates_without_a_completed_summary() {
    let events = RefCell::new(Vec::new());
    let summaries = RefCell::new(Vec::new());
    let trace = Trace::new(Identity::new(Kind::Stop), |event| {
        events.borrow_mut().push(event)
    });
    let counters = AudioDiagnostics::new(48_000, Default::default());
    let mut source = Some(fixture::Panicking { counters });
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        trace.close_audio(
            &mut source,
            Source::SystemAudio,
            |source| source.counters.clone(),
            |event| summaries.borrow_mut().push(event),
        );
    }));
    assert_eq!(
        panic.unwrap_err().downcast_ref::<&str>(),
        Some(&"owned source-close panic")
    );
    assert!(
        source.is_none(),
        "the replaced source must not close twice while unwinding"
    );
    assert!(summaries.into_inner().is_empty());
    let events = events.into_inner();
    assert_eq!(events.len(), 2);
    assert_eq!(
        (events[0].stage, events[0].phase),
        (Stage::SystemAudio, Phase::Begin)
    );
    assert_eq!(
        (events[1].stage, events[1].phase),
        (Stage::SystemAudio, Phase::Unwinding)
    );
}

#[test]
fn summary_has_exact_numeric_grammar_and_known_maximum_width() {
    let counters = AudioSnapshot {
        sample_rate: u32::MAX,
        callbacks: u64::MAX,
        callback_frames: u64::MAX,
        queue_dropped_frames: u64::MAX,
        provisional_origins: u64::MAX,
        chain_starts: u64::MAX,
        chain_restarts: u64::MAX,
    };
    let summary = Summary {
        pid: u32::MAX,
        operation: u64::MAX,
        kind: Kind::Discard,
        source: Source::SystemAudio,
        counters,
    };
    let line = summary.line();
    assert_eq!(
        line,
        "pid=4294967295 operation=18446744073709551615 kind=discard source=system_audio sample_rate=4294967295 callbacks=18446744073709551615 callback_frames=18446744073709551615 queue_dropped_frames=18446744073709551615 provisional_origins=18446744073709551615 chain_starts=18446744073709551615 chain_restarts=18446744073709551615"
    );
    assert_eq!(line.len(), 322);
    assert_eq!(line.split(' ').count(), 11);
    assert!(!line.contains(['\n', '\r']));
    for kind in [Kind::Stop, Kind::Discard, Kind::Drop] {
        for source in [Source::Microphone, Source::SystemAudio] {
            let line = Summary {
                kind,
                source,
                ..summary
            }
            .line();
            assert_eq!(
                line.split(' ').nth(2),
                Some(format!("kind={}", kind.name()).as_str())
            );
            assert_eq!(
                line.split(' ').nth(3),
                Some(format!("source={}", source.name()).as_str())
            );
        }
    }
}
