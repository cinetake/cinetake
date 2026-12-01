use super::*;

pub(super) fn add(timeline: &mut Timeline, track: usize, annotation: Annotation) -> ClipId {
    add_at(timeline, track, annotation, Time::ZERO)
}

pub(super) fn add_at(
    timeline: &mut Timeline,
    track: usize,
    annotation: Annotation,
    at: Time,
) -> ClipId {
    timeline
        .insert_clip(
            track,
            Clip::new(
                at,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap()
}

pub(super) fn group(timeline: &mut Timeline, track: usize, child: Timeline) -> ClipId {
    timeline
        .insert_clip(
            track,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(20.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(40.0)),
            ),
        )
        .unwrap()
}

pub(super) fn bound(mut annotation: Annotation, track: TrackId) -> Annotation {
    annotation.audio_source = Binding::TrackPreMaster(track);
    annotation
}

pub(super) fn local(scope: &[ClipId], track: TrackId) -> SourceKey {
    SourceKey::LocalTrack {
        scope: scope.to_vec(),
        track,
    }
}

pub(super) fn manifest(project: Project) -> ScopeManifest {
    ScopeManifest::new(Arc::new(project), ScopeLimits::default()).unwrap()
}

pub(super) fn set_binding(project: &mut Project, id: ClipId, binding: Binding) {
    let place = project.timeline.find(id).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut project.timeline.tracks[place.track].clips[place.index].source
    else {
        panic!("annotation fixture");
    };
    annotation.audio_source = binding;
}
