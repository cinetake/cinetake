//! Clipboard and composition operations keep only proven local audio identities.

use ct_model::annotation::AudioVisualizerSource as Source;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Editor, Group, Project, Time, Timeline};

#[path = "audio_binding_edits/clipboard.rs"]
mod clipboard;
#[path = "audio_binding_edits/groups.rs"]
mod groups;

fn s(seconds: i64) -> Time {
    Time::from_seconds(seconds as f64)
}

fn color(timeline: &mut Timeline, track: usize, start: i64, duration: i64) -> ClipId {
    timeline
        .insert_clip(
            track,
            Clip::new(
                s(start),
                s(duration),
                ClipSource::Color([40, 80, 120, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap()
}

fn visual(timeline: &mut Timeline, track: usize, source: Source, start: i64) -> ClipId {
    let mut annotation = Annotation::audio_spectrum();
    annotation.audio_source = source;
    timeline
        .insert_clip(
            track,
            Clip::new(
                s(start),
                s(1),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap()
}

fn source(timeline: &Timeline, id: ClipId) -> Source {
    match &timeline.clip(id).unwrap().source {
        ClipSource::Annotation(annotation) => annotation.audio_source,
        _ => panic!("expected visualizer"),
    }
}

fn child(timeline: &Timeline, id: ClipId) -> &Timeline {
    match &timeline.clip(id).unwrap().source {
        ClipSource::Group(group) => &group.timeline,
        _ => panic!("expected composition"),
    }
}

fn pair() -> (Timeline, ClipId, ClipId) {
    let mut timeline = Timeline::with_tracks(3);
    let target = timeline.tracks[0].id;
    let audio = color(&mut timeline, 0, 0, 1);
    let visual = visual(&mut timeline, 1, Source::TrackPreMaster(target), 0);
    (timeline, audio, visual)
}

#[path = "audio_binding_edits/timing.rs"]
mod timing;
