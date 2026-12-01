use super::*;

#[test]
fn typed_source_publications_keep_fixed_pages_and_requested_history_across_boundaries() {
    let modes = [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ];
    let owner = manifest(&modes, 129);
    assert_eq!(owner.retained_bytes(), 129 * (8 + 16 + 144));
    let h = Harness::new(owner.clone(), true, None);
    for count in [1, 4, 5, 63, 64, 65, 100, 127, 128, 129] {
        let wanted: Vec<_> = (0..3)
            .map(|source| request(&owner, source, count))
            .collect();
        h.worker.request_frame(&owner, &wanted, 0).unwrap();
        for _ in 0..3 {
            let visit = h.visit();
            assert_eq!(visit.target, count);
            assert!(visit.target - visit.from <= 100);
            visit.release();
        }
        for (source, mode) in modes.into_iter().enumerate() {
            let at = request(&owner, source, count);
            assert_eq!(
                ready(|| h.worker.lookup(&at)),
                bucket(source, count).envelope.peak()
            );
            for earlier in [1, count.saturating_sub(1).max(1), count] {
                let at = request(&owner, source, earlier);
                assert_eq!(
                    ready(|| h.worker.lookup(&at)),
                    bucket(source, earlier).envelope.peak()
                );
                if mode.supports_waveform() {
                    assert!(ready(|| h.worker.lookup_window(&at)) == window(source, earlier));
                }
                if mode == PayloadMode::Spectrum {
                    let snapshot = ready(|| h.worker.lookup_spectrum(&at));
                    assert!(snapshot.window == window(source, earlier));
                    assert_eq!(
                        snapshot.bands,
                        (earlier >= 5).then_some(bucket(source, earlier).bands)
                    );
                }
            }
        }
    }
    // A whole frame now asks only for an old point. Known future history must not
    // replace its requested bands, and clearing demand must not discard pages.
    let old = request(&owner, 2, 65);
    h.worker
        .request_frame(&owner, &[request(&owner, 2, 65)], 64)
        .unwrap();
    let snapshot = ready(|| h.worker.lookup_spectrum(&old));
    assert_eq!(snapshot.bands, Some(bucket(2, 65).bands));
    assert!(snapshot.window == window(2, 65));
    h.worker.request_frame(&owner, &[], 0).unwrap();
    assert_eq!(
        ready(|| h.worker.lookup(&old)),
        bucket(2, 65).envelope.peak()
    );
    h.finish();
    assert_eq!(h.factories(), vec![1; 3]);
}
