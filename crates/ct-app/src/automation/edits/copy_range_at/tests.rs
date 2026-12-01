use super::*;
use ct_model::{Clip, ClipSource, Timeline};
fn ms(n: i64) -> Time {
    Time::from_millis(n)
}
#[test]
fn range_copy_keeps_global_row_base_crops_normally_and_refuses_tiny_parts_or_fallback() {
    let mut original = Project::default();
    original.timeline = Timeline::with_tracks(4);
    original
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(100),
                ClipSource::Color([1; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let source = original
        .timeline
        .insert_clip(
            1,
            Clip::new(
                ms(1000),
                ms(2000),
                ClipSource::Color([255, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    original
        .timeline
        .captions
        .add(ms(1600), ms(1900), "Manual cue is not copied".into());
    original
        .timeline
        .add_marker(ms(1700), "Lane marker is not copied");
    let target = original.timeline.tracks[2].id;
    let mut expected = original.clone();
    let mut content = expected.timeline.copy_range(ms(1500), ms(2500));
    content.captions.clear();
    content.preserve_external_audio_sources = true;
    let reference = expected.timeline.paste(&content, ms(5000), 3).unwrap();
    let mut project = original.clone();
    let created = copy(&mut project, ms(1500), ms(2500), ms(5000), target).unwrap();
    assert_eq!(created, reference);
    assert_eq!(project, expected);
    assert!(
        project.timeline.tracks[2].clips.is_empty(),
        "global nonempty row0 leaves source row1 offset1 even though row0 is outside range"
    );
    let part = project.timeline.clip(created[0]).unwrap();
    assert_eq!(part.start, ms(5000));
    assert_eq!(part.duration, ms(1000));
    assert_eq!(part.source_in, ms(500));
    assert_eq!(
        project.timeline.clip(source),
        original.timeline.clip(source)
    );
    for reason in 0..7 {
        let mut project = original.clone();
        let mut from = ms(1500);
        let mut to = ms(2500);
        let mut at = ms(5000);
        let mut destination = target;
        match reason {
            0 => {
                from = Time(ms(3000).ticks() - 1);
                to = ms(3000);
            }
            1 => to = ms(4000),
            2 => destination = project.timeline.tracks[3].id,
            3 => {
                project
                    .timeline
                    .insert_clip(
                        3,
                        Clip::new(
                            ms(5000),
                            ms(1000),
                            ClipSource::Color([2; 4]),
                            Time::ZERO,
                            None,
                        ),
                    )
                    .unwrap();
            }
            4 => project.timeline.tracks[1].locked = true,
            5 => project.timeline.tracks[3].magnetic = true,
            6 => at = Time(i64::MAX),
            _ => unreachable!(),
        }
        let before = project.clone();
        assert!(
            copy(&mut project, from, to, at, destination).is_err(),
            "reason {reason}"
        );
        assert_eq!(project, before, "reason {reason}");
    }
}
