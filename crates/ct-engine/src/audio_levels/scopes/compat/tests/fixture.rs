use super::*;

pub(super) fn project() -> Project {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    project.media.push(MediaItem {
        id: MediaId(1),
        path: "generated-metadata-only.wav".into(),
        name: "Metadata".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_seconds(6.0),
            container: "wav".into(),
            video: Vec::new(),
            audio: vec![AudioStreamInfo {
                index: 0,
                sample_rate: 48_000,
                channels: 2,
                codec: "pcm".into(),
                bit_rate: None,
                title: None,
            }],
            file_size: 1,
            is_still_image: false,
        },
        provenance: None,
    });
    insert_audio(&mut project.timeline);
    insert_annotation(
        &mut project.timeline,
        1,
        Annotation::audio_level_bars(),
        Time::ZERO,
    );
    let mut child = Timeline::with_tracks(2);
    insert_audio(&mut child);
    let mut annotation = Annotation::audio_spectrum();
    annotation.audio_source = Binding::TrackPreMaster(child.tracks[0].id);
    insert_annotation(&mut child, 1, annotation, Time::ZERO);
    project
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(6.0)),
            ),
        )
        .unwrap();
    project.timeline.validate().unwrap();
    project
}

fn insert_audio(timeline: &mut Timeline) {
    timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                },
                Time::ZERO,
                Some(Time::from_seconds(6.0)),
            ),
        )
        .unwrap();
}

pub(super) fn insert_annotation(
    timeline: &mut Timeline,
    track: usize,
    annotation: Annotation,
    start: Time,
) {
    timeline
        .insert_clip(
            track,
            Clip::new(
                start,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
}

pub(super) fn annotation(clip: &mut Clip) -> &mut Annotation {
    let ClipSource::Annotation(annotation) = &mut clip.source else {
        panic!("annotation fixture")
    };
    annotation
}

pub(super) fn group(clip: &mut Clip) -> &mut Group {
    let ClipSource::Group(group) = &mut clip.source else {
        panic!("group fixture")
    };
    group
}

pub(super) fn root_annotation(project: &mut Project) -> &mut Annotation {
    annotation(&mut project.timeline.tracks[1].clips[0])
}

pub(super) fn child(project: &mut Project) -> &mut Timeline {
    &mut group(&mut project.timeline.tracks[2].clips[0]).timeline
}

pub(super) fn paired_groups() -> Project {
    let mut project = project();
    child(&mut project).tracks[0].clips[0].duration = Time::from_seconds(6.0);
    let first = &mut project.timeline.tracks[2].clips[0];
    first.duration = Time::from_seconds(1.0);
    first.speed = Speed::from_factor(2.0);
    let mut second = first.clone();
    second.start = Time::from_seconds(1.0);
    second.source_in = Time::from_seconds(2.0);
    project.timeline.insert_clip(2, second).unwrap();
    project.timeline.validate().unwrap();
    project
}

pub(super) fn assert_both(old: &Project, new: &Project, expected: bool, context: &str) {
    assert_eq!(compatible(old, new), expected, "forward: {context}");
    assert_eq!(compatible(new, old), expected, "reverse: {context}");
}
