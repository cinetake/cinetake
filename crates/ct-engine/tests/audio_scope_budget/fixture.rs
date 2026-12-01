use super::*;

pub(super) const PEAK_BYTES: usize = 8;
pub(super) const WAVE_BYTES: usize = 16;
pub(super) const SPECTRUM_BYTES: usize = 144;

pub(super) fn annotation(mode: PayloadMode) -> Annotation {
    match mode {
        PayloadMode::Peaks => Annotation::audio_level_bars(),
        PayloadMode::Waveform => Annotation::audio_waveform(),
        PayloadMode::Spectrum => Annotation::audio_spectrum(),
    }
}

/// Each source gets its own generated TrackId; annotation tracks are separate.
pub(super) fn locals(modes: &[PayloadMode]) -> (Project, Vec<(TrackId, ClipId)>) {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(modes.len().max(1));
    let mut ids = Vec::new();
    for (index, &mode) in modes.iter().enumerate() {
        let source = project.timeline.tracks[index].id;
        let clip = insert(
            &mut project,
            mode,
            AudioVisualizerSource::TrackPreMaster(source),
        );
        ids.push((source, clip));
    }
    project.timeline.validate().unwrap();
    (project, ids)
}

pub(super) fn insert(
    project: &mut Project,
    mode: PayloadMode,
    source: AudioVisualizerSource,
) -> ClipId {
    let mut value = annotation(mode);
    value.audio_source = source;
    let track = project.timeline.tracks.len();
    project.timeline.add_track(track);
    project
        .timeline
        .insert_clip(
            track,
            Clip::new(
                Time::ZERO,
                // Covers every legacy one-source capacity plus an over-budget
                // request, so a visibility cutoff cannot mask admission errors.
                Time::from_seconds(100_000.0),
                ClipSource::Annotation(Box::new(value)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap()
}

pub(super) fn limits(evaluator_bytes: usize, mirror_bytes: usize) -> ScopeLimits {
    ScopeLimits {
        evaluator_bytes,
        mirror_bytes,
        ..ScopeLimits::default()
    }
}

pub(super) fn count(manifest: &ScopeManifest, clip: ClipId, buckets: u64) -> u64 {
    let at = Time::from_millis(i64::try_from(buckets).unwrap() * 10);
    let ScopedRequest::Source(source) = manifest.request(&[], clip, at).unwrap() else {
        panic!("a valid bound source must produce a request")
    };
    assert_eq!(source.time(), at);
    source.completed_buckets()
}

pub(super) fn assert_over(manifest: &ScopeManifest, clip: ClipId, requested: u64, limit: usize) {
    let at = Time::from_millis(i64::try_from(requested).unwrap() * 10);
    assert!(matches!(
        manifest.request(&[], clip, at),
        Err(ScopeError::BudgetExceeded { requested: actual, limit: cap })
            if actual == requested && cap == limit
    ));
}
