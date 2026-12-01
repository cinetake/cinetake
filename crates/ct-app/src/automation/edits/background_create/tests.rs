use super::*;
use ct_model::{BackgroundKind, ClipSource, Project};
fn ms(n: i64) -> Time {
    Time::from_millis(n)
}
#[test]
fn default_background_creation_preserves_other_content_and_refuses_unsafe_destination() {
    let mut original = Project::default();
    let track = original.timeline.tracks[0].id;
    original
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    original
        .timeline
        .captions
        .add(ms(3200), ms(3700), "Retained cue".into());
    original.timeline.add_marker(ms(500), "Retained marker");
    for (kind, model) in [
        (BackgroundCreateKind::Gradient, BackgroundKind::Gradient),
        (BackgroundCreateKind::Radial, BackgroundKind::Radial),
        (BackgroundCreateKind::Flow, BackgroundKind::Flow),
        (BackgroundCreateKind::Waves, BackgroundKind::Waves),
        (BackgroundCreateKind::Stripes, BackgroundKind::Stripes),
        (BackgroundCreateKind::Bokeh, BackgroundKind::Bokeh),
    ] {
        let mut project = original.clone();
        let id = insert(
            &mut project,
            track,
            ms(2000).ticks(),
            ms(1000).ticks(),
            kind,
        )
        .unwrap();
        let clip = project.timeline.clip(id).unwrap();
        assert_eq!(clip.start, ms(2000));
        assert_eq!(clip.duration, ms(1000));
        assert_eq!(clip.source_in, Time::ZERO);
        assert_eq!(clip.source_len, None);
        let ClipSource::Background(background) = &clip.source else {
            panic!("exact procedural source");
        };
        assert_eq!(background.kind, model);
        assert_eq!(
            background.colors,
            [
                [38, 52, 120, 255],
                [112, 64, 160, 255],
                [232, 110, 120, 255]
            ]
        );
        assert_eq!(
            (background.speed, background.scale, background.angle),
            (1.0, 1.0, 30.0)
        );
        let mut expected = original.clone();
        let expected_id = expected
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(2000),
                    ms(1000),
                    ClipSource::Background(Background::new(model)),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        assert_eq!(id, expected_id);
        assert_eq!(project, expected);
    }
    for reason in 0..7 {
        let mut project = original.clone();
        let mut target = track;
        let mut start = ms(2000).ticks();
        let mut duration = ms(1000).ticks();
        match reason {
            0 => project.timeline.tracks[0].locked = true,
            1 => project.timeline.tracks[0].magnetic = true,
            2 => project.timeline.tracks[1].id = track,
            3 => start = ms(500).ticks(),
            4 => {
                start = i64::MAX;
                duration = 705600;
            }
            5 => duration = 705599,
            6 => target = TrackId(u64::MAX),
            _ => unreachable!(),
        }
        let before = project.clone();
        assert!(
            insert(
                &mut project,
                target,
                start,
                duration,
                BackgroundCreateKind::Flow
            )
            .is_err(),
            "reason {reason}"
        );
        assert_eq!(project, before, "reason {reason}");
    }
    let mut project = original;
    let id = insert(
        &mut project,
        track,
        i64::MAX - 705600,
        705600,
        BackgroundCreateKind::Bokeh,
    )
    .unwrap();
    assert_eq!(project.timeline.clip(id).unwrap().end(), Time(i64::MAX));
}
