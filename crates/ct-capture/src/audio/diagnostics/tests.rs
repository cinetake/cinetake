use super::*;

#[test]
fn new_handles_keep_native_rates_and_share_only_the_supplied_drop_counter() {
    let dropped = Arc::new(AtomicU64::new(17));
    for rate in [0, 44_100, 48_000, 96_000] {
        let diagnostics = AudioDiagnostics::new(rate, dropped.clone());
        assert_eq!(
            diagnostics.snapshot(),
            AudioSnapshot {
                sample_rate: rate,
                callbacks: 0,
                callback_frames: 0,
                queue_dropped_frames: 17,
                provisional_origins: 0,
                chain_starts: 0,
                chain_restarts: 0,
            }
        );
    }
    let first = AudioDiagnostics::new(44_100, dropped.clone());
    let second = AudioDiagnostics::new(48_000, dropped.clone());
    first.callback(441);
    first.chain_started();
    let cloned = first.clone();
    cloned.callback(441);
    cloned.chain_restarted();
    dropped.store(23, Ordering::Relaxed);
    assert_eq!(first.snapshot(), cloned.snapshot());
    assert_eq!(
        (first.snapshot().callbacks, first.snapshot().callback_frames),
        (2, 882)
    );
    assert_eq!(
        (
            first.snapshot().chain_starts,
            first.snapshot().chain_restarts
        ),
        (1, 1)
    );
    assert_eq!(second.snapshot().callbacks, 0);
    assert_eq!(second.snapshot().queue_dropped_frames, 23);
}

#[test]
fn every_new_count_saturates_instead_of_wrapping() {
    let diagnostics = AudioDiagnostics::default();
    for counter in [
        &diagnostics.0.callbacks,
        &diagnostics.0.callback_frames,
        &diagnostics.0.provisional_origins,
        &diagnostics.0.chain_starts,
        &diagnostics.0.chain_restarts,
    ] {
        counter.store(u64::MAX - 1, Ordering::Relaxed);
    }
    diagnostics.callback(usize::MAX);
    diagnostics.callback(usize::MAX);
    for _ in 0..3 {
        diagnostics.provisional_origin();
        diagnostics.chain_started();
        diagnostics.chain_restarted();
    }
    assert_eq!(
        diagnostics.snapshot(),
        AudioSnapshot {
            sample_rate: 0,
            callbacks: u64::MAX,
            callback_frames: u64::MAX,
            queue_dropped_frames: 0,
            provisional_origins: u64::MAX,
            chain_starts: u64::MAX,
            chain_restarts: u64::MAX,
        }
    );
}

#[test]
fn zero_frames_still_count_a_callback_without_changing_other_observations() {
    let diagnostics = AudioDiagnostics::new(48_000, Arc::new(AtomicU64::new(0)));
    diagnostics.callback(0);
    assert_eq!(
        diagnostics.snapshot(),
        AudioSnapshot {
            sample_rate: 48_000,
            callbacks: 1,
            callback_frames: 0,
            queue_dropped_frames: 0,
            provisional_origins: 0,
            chain_starts: 0,
            chain_restarts: 0,
        }
    );
}

#[test]
fn empty_default_and_existing_queue_count_remain_controls() {
    let diagnostics = AudioDiagnostics::default();
    let initial = diagnostics.snapshot();
    assert_eq!(
        initial,
        AudioSnapshot {
            sample_rate: 0,
            callbacks: 0,
            callback_frames: 0,
            queue_dropped_frames: 0,
            provisional_origins: 0,
            chain_starts: 0,
            chain_restarts: 0,
        }
    );
    diagnostics.0.dropped.store(u64::MAX, Ordering::Relaxed);
    let counted = diagnostics.snapshot();
    assert_eq!(counted.queue_dropped_frames, u64::MAX);
    assert_eq!(
        AudioSnapshot {
            queue_dropped_frames: 0,
            ..counted
        },
        initial
    );
}
