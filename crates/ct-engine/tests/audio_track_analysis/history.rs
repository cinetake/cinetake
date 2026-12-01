use super::*;
use ct_model::audio::{Compressor, Ducking};

#[test]
fn late_first_selected_request_replays_nested_compressor_and_full_sidechain_history() {
    let fixture = Fixture::new(2);
    let mut child = fixture.project();
    child.timeline.tracks[0].clips[0].audio.effects.compressor = Some(Compressor {
        threshold_db: -18.0,
        ratio: 10.0,
        attack_ms: 1.0,
        release_ms: 1800.0,
        makeup_db: 0.0,
        knee_db: 0.0,
    });
    let mut project = support::wrap(child);
    project.timeline.tracks[0].volume = 0.5;
    project.timeline.tracks[0].ducking = Some(Ducking {
        depth_db: 12.0,
        threshold_db: -50.0,
        attack_ms: 25.0,
        release_ms: 500.0,
    });
    let sidechain = fixture.project().timeline.tracks[0].clips[0].clone();
    project.timeline.insert_clip(1, sidechain).unwrap();
    let track = project.timeline.tracks[0].id;
    let expected = oracle::expected(&bus_pcm(Arc::new(project.clone()), track, 120));
    let mut filtered = project.clone();
    filtered.timeline.tracks[1].muted = true;
    let without_key = bus_pcm(Arc::new(filtered), track, 120);
    assert!(
        (peaks(&without_key)[99][0] - expected[99].window[99].peak().0[0]).abs() > 0.003,
        "the unselected sidechain must actually change the selected contribution"
    );
    let mut cropped = project.clone();
    for root in &mut cropped.timeline.tracks {
        for clip in &mut root.clips {
            clip.source_in += at_bucket_end(99);
            clip.duration -= at_bucket_end(99);
        }
    }
    let lost_history = peaks(&bus_pcm(Arc::new(cropped), track, 1))[0];
    assert!(
        (lost_history[0] - expected[99].window[99].peak().0[0]).abs() > 0.003,
        "freshly processing the late source interval must differ from its zero-origin history"
    );
    let project = Arc::new(project);
    for mode in [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ] {
        let source = AnalysisSource::RootTrackPreMaster(track);
        let mut late =
            LevelEvaluator::with_source(project.clone(), source, config(mode, 120)).unwrap();
        assert_summary(&mut late, mode, 100, &expected[99]);
        let mut sequential =
            LevelEvaluator::with_source(project.clone(), source, config(mode, 120)).unwrap();
        for count in 1..=120 {
            assert_summary(&mut sequential, mode, count, &expected[count - 1]);
        }
        for count in [1, 4, 5, 80, 100, 120, 99] {
            assert_summary(&mut late, mode, count, &expected[count - 1]);
        }
        assert_eq!(late.completed_buckets(), 120);
        assert_eq!(sequential.completed_buckets(), 120);
    }
}
