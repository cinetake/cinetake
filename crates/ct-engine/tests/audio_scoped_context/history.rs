use super::*;
use ct_model::audio::{Compressor, Ducking};

#[test]
fn nested_context_retains_unselected_sidechain_and_descendant_history_in_all_modes() {
    let fixture = Fixture::new(2);
    let mut descendant = fixture.project();
    descendant.timeline.tracks[0].clips[0]
        .audio
        .effects
        .compressor = Some(Compressor {
        threshold_db: -18.0,
        ratio: 10.0,
        attack_ms: 1.0,
        release_ms: 1800.0,
        makeup_db: 0.0,
        knee_db: 0.0,
    });
    let mut local = support::wrap(descendant);
    local.timeline.tracks[0].volume = 0.5;
    local.timeline.tracks[0].ducking = Some(Ducking {
        depth_db: 12.0,
        threshold_db: -50.0,
        attack_ms: 25.0,
        release_ms: 500.0,
    });
    let sidechain = fixture.project().timeline.tracks[0].clips[0].clone();
    local.timeline.insert_clip(1, sidechain).unwrap();
    let track = local.timeline.tracks[0].id;
    let expected = oracle::expected(&bus_pcm(Arc::new(local.clone()), track, 120));
    assert!(expected[99].window[99].peak().0[0] > 0.0001);

    let mut filtered = local.clone();
    filtered.timeline.tracks[1].muted = true;
    let without_key = peaks(&bus_pcm(Arc::new(filtered), track, 120));
    assert!(
        (without_key[99][0] - expected[99].window[99].peak().0[0]).abs() > 0.003,
        "removing the unselected key track must change the measured contribution"
    );
    let mut cropped = local.clone();
    for track in &mut cropped.timeline.tracks {
        for clip in &mut track.clips {
            clip.source_in += at_bucket_end(99);
            clip.duration -= at_bucket_end(99);
        }
    }
    let fresh_late = peaks(&bus_pcm(Arc::new(cropped), track, 1))[0];
    assert!(
        (fresh_late[0] - expected[99].window[99].peak().0[0]).abs() > 0.003,
        "the late interval must depend on its preceding compressor/ducker history"
    );

    for mode in MODES {
        let mut declared = local.clone();
        let annotation = insert(
            &mut declared,
            mode,
            AudioVisualizerSource::TrackPreMaster(track),
        );
        let mut root = support::wrap(declared);
        // A mistaken root-context tap is observably different from this local bus.
        root.timeline.tracks[0].clips[0].audio.volume.value = 0.01;
        let scope = vec![root.timeline.tracks[0].clips[0].id];
        let key = SourceKey::LocalTrack {
            scope: scope.clone(),
            track,
        };
        let manifest = Arc::new(
            ScopeManifest::new(Arc::new(root), limits(120 * mode.bucket_bytes())).unwrap(),
        );
        assert_eq!(manifest.sources().len(), 1);
        assert_eq!(manifest.sources()[0].config.max_buckets, 120);
        let mut late = ScopedEvaluator::new(manifest.clone(), key.clone()).unwrap();
        assert_summary(
            &mut late,
            &request(&manifest, &scope, annotation, 100),
            mode,
            &expected[99],
        );
        let mut sequential = ScopedEvaluator::new(manifest.clone(), key).unwrap();
        for count in 1..=120 {
            assert_summary(
                &mut sequential,
                &request(&manifest, &scope, annotation, count),
                mode,
                &expected[count - 1],
            );
        }
        for count in [1, 4, 5, 80, 100, 120, 99] {
            assert_summary(
                &mut late,
                &request(&manifest, &scope, annotation, count),
                mode,
                &expected[count - 1],
            );
        }
        assert_eq!(late.completed_buckets(), 120);
        assert_eq!(sequential.completed_buckets(), 120);
        assert!(!late.is_interrupted());
    }
}
