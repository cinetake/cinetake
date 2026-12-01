//! The source adapter must pass the requested clock to the actual track mixer.
use super::*;

#[test]
fn track_source_preserves_requested_sample_position_and_typed_mismatch() {
    let project = Arc::new(Project::default());
    let track = project.timeline.tracks[0].id;
    let mut source = SourceMixer::new(project, AnalysisSource::RootTrackPreMaster(track)).unwrap();
    let mut output = [99.0; 960];
    assert_eq!(
        source.render_interruptible(Time::from_samples(480, SAMPLE_RATE), &mut output, &|| false),
        Err(LevelError::Source(TrackBusError::NonContiguous))
    );
    assert_eq!(
        output, [99.0; 960],
        "invalid requested clock is rejected before output mutation"
    );
    source
        .render_interruptible(Time::ZERO, &mut output, &|| false)
        .unwrap();
    assert_eq!(output, [0.0; 960]);
    output.fill(99.0);
    assert_eq!(
        source.render_interruptible(Time::from_samples(481, SAMPLE_RATE), &mut output, &|| false),
        Err(LevelError::Source(TrackBusError::NonContiguous))
    );
    assert_eq!(output, [99.0; 960]);
    source
        .render_interruptible(Time::from_samples(480, SAMPLE_RATE), &mut output, &|| false)
        .unwrap();
    assert_eq!(output, [0.0; 960]);
    assert_eq!(
        source.render_interruptible(Time::from_samples(960, SAMPLE_RATE), &mut output, &|| true),
        Err(LevelError::Interrupted)
    );
    assert_eq!(output, [0.0; 960]);
}
