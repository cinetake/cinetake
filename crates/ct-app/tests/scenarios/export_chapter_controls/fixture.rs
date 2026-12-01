use super::*;
use ct_model::timeline::{ClipMarker, MarkerId};
use ct_model::{Clip, ClipId, ClipSource, Group, Speed, Timeline};

#[derive(Clone, Copy, Debug)]
pub enum Case {
    Clip,
    Nested,
    NestedTrimmed,
    Root,
    None,
    Trimmed,
}

impl Case {
    pub fn title(self) -> &'static str {
        match self {
            Self::Nested | Self::NestedTrimmed => "Nested chapter Б",
            _ => "Attached chapter α",
        }
    }
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Nested | Self::NestedTrimmed => "nested",
            _ => "clip",
        }
    }
}

fn s(value: f64) -> Time {
    Time::from_seconds(value)
}
fn color(start: f64, duration: f64, source: f64) -> Clip {
    Clip::new(
        s(start),
        s(duration),
        ClipSource::Color([31, 87, 139, 255]),
        s(source),
        None,
    )
}

pub fn project(case: Case) -> (Project, Option<ClipId>) {
    let mut project = Project::default();
    project.settings.canvas = [320, 180];
    if matches!(case, Case::Nested | Case::NestedTrimmed) {
        let mut child = Timeline::with_tracks(1);
        child.insert_clip(0, color(0.0, 6.0, 0.0)).unwrap();
        child.add_marker(s(3.0), case.title());
        // The ordinary case maps child 3 to root 1 + (3 - 1) / 2 = 2.
        // The trimmed case retains child [4, 6), hiding point 3 in the root.
        let trimmed = matches!(case, Case::NestedTrimmed);
        let mut wrapper = Clip::new(
            s(1.0),
            s(if trimmed { 1.0 } else { 2.0 }),
            ClipSource::Group(Box::new(Group::new(child))),
            s(if trimmed { 4.0 } else { 1.0 }),
            Some(s(6.0)),
        );
        wrapper.speed = Speed::from_factor(2.0);
        let group = project.timeline.insert_clip(0, wrapper).unwrap();
        return (project, Some(group));
    }
    let mut clip = color(1.0, 2.0, 2.0);
    if matches!(case, Case::Clip | Case::Trimmed) {
        clip.markers.push(ClipMarker {
            id: MarkerId(1),
            source_time: s(if matches!(case, Case::Trimmed) {
                1.0
            } else {
                3.0
            }),
            label: case.title().into(),
        });
    }
    project.timeline.insert_clip(0, clip).unwrap();
    if matches!(case, Case::Root) {
        project.timeline.add_marker(s(2.0), "Root chapter");
    }
    if matches!(case, Case::Clip) {
        // Chapter metadata remains eligible on hidden/muted tracks.
        project.timeline.tracks[0].hidden = true;
        project.timeline.tracks[0].muted = true;
    }
    (project, None)
}
