//! Generated local contexts through the real synchronous scoped adapter.
use std::sync::Arc;

use ct_engine::audio_levels::scopes::{
    ExecutionError, ResolvedSource, ScopeError, ScopeLimits, ScopeManifest, ScopedEvaluator,
    ScopedRequest, SourceKey,
};
use ct_engine::audio_levels::{
    AnalysisConfig, LevelError, PayloadMode, SpectrumSnapshot, StereoEnvelope, StereoPeak,
    WINDOW_BUCKETS,
};
use ct_engine::mixer::TrackBusMixer;
use ct_model::annotation::AudioVisualizerSource;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Project, Time, TrackId};

#[path = "audio_scoped_context/admission.rs"]
mod admission;
#[path = "audio_scoped_context/clicks.rs"]
mod clicks;
#[path = "audio_envelopes_integration/oracle.rs"]
mod envelope_oracle;
#[path = "audio_scoped_context/history.rs"]
mod history;
#[path = "audio_spectrum_integration/oracle.rs"]
mod oracle;
#[path = "audio_levels_integration/support.rs"]
mod support;
use support::{BUCKET, Fixture, RATE, at_bucket_end, near, peaks, reference_pcm};

const MODES: [PayloadMode; 3] = [
    PayloadMode::Peaks,
    PayloadMode::Waveform,
    PayloadMode::Spectrum,
];

fn insert(project: &mut Project, mode: PayloadMode, source: AudioVisualizerSource) -> ClipId {
    let mut annotation = match mode {
        PayloadMode::Peaks => Annotation::audio_level_bars(),
        PayloadMode::Waveform => Annotation::audio_waveform(),
        PayloadMode::Spectrum => Annotation::audio_spectrum(),
    };
    annotation.audio_source = source;
    let track = project.timeline.tracks.len();
    project.timeline.add_track(track);
    project
        .timeline
        .insert_clip(
            track,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap()
}

fn limits(bytes: usize) -> ScopeLimits {
    ScopeLimits {
        evaluator_bytes: bytes,
        mirror_bytes: bytes,
        ..ScopeLimits::default()
    }
}

fn request<'a>(
    manifest: &'a ScopeManifest,
    scope: &[ClipId],
    annotation: ClipId,
    count: usize,
) -> ResolvedSource<'a> {
    let ScopedRequest::Source(request) = manifest
        .request(scope, annotation, at_bucket_end(count))
        .unwrap()
    else {
        panic!("a bound generated visualizer must resolve")
    };
    assert_eq!(request.time(), at_bucket_end(count));
    assert_eq!(request.completed_buckets(), count as u64);
    request
}

/// This reference receives the whole local composition, including its key track.
/// Only the explicit negative controls remove or crop any content.
fn bus_pcm(project: Arc<Project>, track: TrackId, buckets: usize) -> Vec<f32> {
    project.timeline.validate().unwrap();
    project.validate_media_references().unwrap();
    let mut bus = TrackBusMixer::new(project, RATE, track).unwrap();
    let mut output = vec![f32::NAN; buckets * BUCKET * 2];
    for start in (0..buckets * BUCKET).step_by(137) {
        let end = (start + 137).min(buckets * BUCKET);
        bus.render_interruptible(start as u64, &mut output[start * 2..end * 2], || false)
            .unwrap();
    }
    assert_eq!(bus.position(), (buckets * BUCKET) as u64);
    output
}

fn assert_summary(
    evaluator: &mut ScopedEvaluator,
    request: &ResolvedSource<'_>,
    mode: PayloadMode,
    expected: &SpectrumSnapshot,
) {
    let peak = expected.window[WINDOW_BUCKETS - 1].peak();
    match mode {
        PayloadMode::Peaks => near(
            evaluator.evaluate(request, || false).unwrap().0,
            peak.0,
            "scoped peak",
        ),
        PayloadMode::Waveform => envelope_oracle::assert_window(
            &evaluator.evaluate_window(request, || false).unwrap(),
            &expected.window,
            "scoped envelope",
        ),
        PayloadMode::Spectrum => oracle::assert_snapshot(
            &evaluator.evaluate_spectrum(request, || false).unwrap(),
            expected,
            "scoped spectrum",
        ),
    }
    near(
        evaluator.cached(request).unwrap().unwrap().0,
        peak.0,
        "same-context peak projection",
    );
    if mode.supports_waveform() {
        envelope_oracle::assert_envelope(
            evaluator.cached_envelope(request).unwrap().unwrap(),
            expected.window[WINDOW_BUCKETS - 1],
            "same-context signed projection",
        );
        envelope_oracle::assert_window(
            &evaluator.cached_window(request).unwrap().unwrap(),
            &expected.window,
            "same-context cached window",
        );
    }
    if mode == PayloadMode::Spectrum {
        oracle::assert_snapshot(
            &evaluator.cached_spectrum(request).unwrap().unwrap(),
            expected,
            "same-context cached spectrum",
        );
    }
}
