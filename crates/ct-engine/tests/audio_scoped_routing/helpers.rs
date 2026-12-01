use super::*;

pub(super) fn add_visual(
    timeline: &mut Timeline,
    track: usize,
    mode: PayloadMode,
    binding: Binding,
) -> ClipId {
    ensure_track(timeline, track);
    let mut annotation = match mode {
        PayloadMode::Peaks => Annotation::audio_level_bars(),
        PayloadMode::Waveform => Annotation::audio_waveform(),
        PayloadMode::Spectrum => Annotation::audio_spectrum(),
    };
    annotation.audio_source = binding;
    // The visualizer's own source clock is deliberately unrelated to bus time.
    timeline
        .insert_clip(
            track,
            Clip::new(
                Time::from_seconds(7.0),
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::from_seconds(13.0),
                None,
            ),
        )
        .unwrap()
}

fn ensure_track(timeline: &mut Timeline, index: usize) {
    while timeline.tracks.len() <= index {
        timeline.add_track(timeline.tracks.len());
    }
}

pub(super) fn add_group(
    timeline: &mut Timeline,
    track: usize,
    child: Timeline,
    timing: [i64; 3],
    speed: f64,
) -> ClipId {
    ensure_track(timeline, track);
    let [start, duration, source_in] = timing.map(Time::from_millis);
    let mut clip = Clip::new(
        start,
        duration,
        ClipSource::Group(Box::new(Group::new(child))),
        source_in,
        Some(Time::from_seconds(10.0)),
    );
    clip.speed = Speed::from_factor(speed);
    timeline.insert_clip(track, clip).unwrap()
}

pub(super) fn local(scope: &[ClipId], track: TrackId) -> SourceKey {
    SourceKey::LocalTrack {
        scope: scope.to_vec(),
        track,
    }
}

pub(super) fn source<'a>(
    manifest: &'a ScopeManifest,
    path: &[ClipId],
    annotation: ClipId,
    outer: Time,
) -> ResolvedSource<'a> {
    let ScopedRequest::Source(source) = manifest.request(path, annotation, outer).unwrap() else {
        panic!("generated fixture declares this source")
    };
    source
}

pub(super) fn bus_pcm(project: Arc<Project>, track: TrackId, buckets: usize) -> Vec<f32> {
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

pub(super) fn assert_summary(
    evaluator: &mut ScopedEvaluator,
    request: &ResolvedSource<'_>,
    mode: PayloadMode,
    expected: &SpectrumSnapshot,
) {
    match mode {
        PayloadMode::Peaks => near(
            evaluator.evaluate(request, || false).unwrap().0,
            expected.window[WINDOW_BUCKETS - 1].peak().0,
            "scoped peak",
        ),
        PayloadMode::Waveform => envelope_oracle::assert_window(
            &evaluator.evaluate_window(request, || false).unwrap(),
            &expected.window,
            "scoped waveform",
        ),
        PayloadMode::Spectrum => oracle::assert_snapshot(
            &evaluator.evaluate_spectrum(request, || false).unwrap(),
            expected,
            "scoped spectrum",
        ),
    }
    near(
        evaluator.cached(request).unwrap().unwrap().0,
        expected.window[WINDOW_BUCKETS - 1].peak().0,
        "coherent cached peak",
    );
    if mode.supports_waveform() {
        envelope_oracle::assert_envelope(
            evaluator.cached_envelope(request).unwrap().unwrap(),
            expected.window[WINDOW_BUCKETS - 1],
            "coherent cached envelope",
        );
        envelope_oracle::assert_window(
            &evaluator.cached_window(request).unwrap().unwrap(),
            &expected.window,
            "coherent cached window",
        );
    } else {
        assert!(evaluator.cached_envelope(request).unwrap().is_none());
        assert!(evaluator.cached_window(request).unwrap().is_none());
    }
    if mode == PayloadMode::Spectrum {
        oracle::assert_snapshot(
            &evaluator.cached_spectrum(request).unwrap().unwrap(),
            expected,
            "coherent cached spectrum",
        );
    } else {
        assert!(evaluator.cached_spectrum(request).unwrap().is_none());
    }
}

pub(super) fn cleanup(fixture: Fixture, path: &std::path::Path) {
    let directory = path.parent().unwrap().to_path_buf();
    drop(fixture);
    assert!(
        !path.exists(),
        "all owned native readers must close before fixture cleanup"
    );
    assert!(
        !directory.exists(),
        "the owned generated directory must be removed"
    );
}
