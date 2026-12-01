use ct_model::{Clip, ClipSource, Group, Project, Speed, Time, Timeline};

pub fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn child(cues: &[(i64, i64, &str)]) -> Timeline {
    let mut timeline = Timeline::with_tracks(1);
    timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(3000),
                ClipSource::Color([16, 32, 64, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    for &(start, end, text) in cues {
        timeline.captions.add(ms(start), ms(end), text.into());
    }
    timeline
}

fn group(timeline: Timeline, start: i64, duration: i64, source: i64, speed: Speed) -> Clip {
    let mut clip = Clip::new(
        ms(start),
        ms(duration),
        ClipSource::Group(Box::new(Group::new(timeline))),
        ms(source),
        Some(ms(3000)),
    );
    clip.speed = speed;
    clip
}

pub fn project() -> Project {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    for (start, end, text) in [
        (500, 1500, "left"),
        (0, 1000, "touching left"),
        (2250, 2500, "root overlap"),
        (3500, 4500, "right"),
        (4000, 5000, "touching end"),
    ] {
        project
            .timeline
            .captions
            .add(ms(start), ms(end), text.into());
    }
    project
        .timeline
        .insert_clip(
            0,
            group(
                child(&[(1000, 2000, "A &amp; <b>Б</b>"), (0, 500, "trimmed")]),
                2000,
                1000,
                500,
                Speed::from_factor(2.0),
            ),
        )
        .unwrap();
    project
        .timeline
        .insert_clip(
            0,
            group(
                child(&[(500, 700, "frozen"), (0, 600, "exclusive frozen boundary")]),
                3000,
                500,
                600,
                Speed::STILL,
            ),
        )
        .unwrap();
    project
        .timeline
        .insert_clip(
            1,
            group(
                child(&[(1000, 2000, "same local id in sibling")]),
                2000,
                1000,
                500,
                Speed::from_factor(2.0),
            ),
        )
        .unwrap();
    project
        .timeline
        .insert_clip(
            2,
            group(
                child(&[(1000, 2000, "hidden")]),
                2000,
                1000,
                500,
                Speed::from_factor(2.0),
            ),
        )
        .unwrap();
    project.timeline.tracks[2].hidden = true;
    project.timeline.validate().unwrap();
    project
}
