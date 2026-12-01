use super::*;

pub(super) fn key(track: TrackId) -> SourceKey {
    SourceKey::LocalTrack {
        scope: Vec::new(),
        track,
    }
}

pub(super) fn manifest(project: Arc<Project>) -> Arc<ScopeManifest> {
    Arc::new(ScopeManifest::new(project, ScopeLimits::default()).unwrap())
}

pub(super) fn add_annotation(project: &mut Project, annotation: Annotation) -> ClipId {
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

pub(super) fn routed(
    fixture: &Fixture,
    mode: PayloadMode,
) -> (Arc<Project>, (TrackId, ClipId), (TrackId, ClipId)) {
    let mut project = fixture.project();
    let copied = project.timeline.tracks[0].clips[0].clone();
    project.timeline.insert_clip(1, copied).unwrap();
    project.timeline.tracks[0].volume = 0.5;
    project.timeline.tracks[1].volume = 0.25;
    let mut ids = Vec::new();
    for index in 0..2 {
        let track = project.timeline.tracks[index].id;
        let mut value = match mode {
            PayloadMode::Peaks => Annotation::audio_level_bars(),
            PayloadMode::Waveform => Annotation::audio_waveform(),
            PayloadMode::Spectrum => Annotation::audio_spectrum(),
        };
        value.audio_source = Binding::TrackPreMaster(track);
        ids.push((track, add_annotation(&mut project, value)));
    }
    project.timeline.validate().unwrap();
    (Arc::new(project), ids[0], ids[1])
}

pub(super) fn request(
    owner: &ScopeManifest,
    annotation: ClipId,
    buckets: usize,
) -> ResolvedSource<'_> {
    match owner
        .request(&[], annotation, at_bucket_end(buckets))
        .unwrap()
    {
        ScopedRequest::Source(source) => source,
        ScopedRequest::Unbound => panic!("fixture needs an admitted source"),
    }
}
