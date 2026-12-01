use super::*;
use ct_model::{Clip, EditLinkId, Timeline};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
#[test]
fn exact_private_paste_keeps_originals_expands_links_and_refuses_fallback_or_partial_publish() {
    let mut original = Project::default();
    original.timeline = Timeline::with_tracks(4);
    let a = original
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(1000),
                ms(1000),
                ClipSource::Color([255, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let b = original
        .timeline
        .insert_clip(
            1,
            Clip::new(
                ms(2000),
                ms(1000),
                ClipSource::Color([0, 0, 255, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    for row in &mut original.timeline.tracks[..2] {
        row.clips[0].edit_link = Some(EditLinkId(91));
    }
    original
        .timeline
        .captions
        .add(ms(1200), ms(1500), "Manual cue stays on originals".into());
    original.timeline.add_marker(ms(2500), "Retained marker");
    let target = original.timeline.tracks[2].id;
    let mut expected = original.clone();
    let mut content = expected.timeline.copy_clips(&[b, a]);
    content.preserve_external_audio_sources = true;
    let reference = expected.timeline.paste(&content, ms(5000), 2).unwrap();
    let mut project = original.clone();
    let created = duplicate(&mut project, &[U64(b.0), U64(a.0)], ms(5000), target).unwrap();
    assert_eq!(created, reference);
    assert_eq!(project, expected);
    assert_eq!(
        project.timeline.tracks[2].clips[0].source,
        ClipSource::Color([255, 0, 0, 255])
    );
    assert_eq!(
        project.timeline.tracks[3].clips[0].source,
        ClipSource::Color([0, 0, 255, 255])
    );
    assert_eq!(project.timeline.tracks[2].clips[0].start, ms(5000));
    assert_eq!(project.timeline.tracks[3].clips[0].start, ms(6000));
    let mut linked = original.clone();
    assert_eq!(
        duplicate(&mut linked, &[U64(a.0)], ms(5000), target).unwrap(),
        reference
    );
    assert_eq!(linked, expected);
    for reason in 0..7 {
        let mut project = original.clone();
        let mut at = ms(5000);
        let mut destination = target;
        match reason {
            0 => project.timeline.tracks[2].locked = true,
            1 => project.timeline.tracks[2].magnetic = true,
            2 => destination = project.timeline.tracks[3].id,
            3 => {
                project
                    .timeline
                    .insert_clip(
                        2,
                        Clip::new(
                            ms(5000),
                            ms(1000),
                            ClipSource::Color([1; 4]),
                            Time::ZERO,
                            None,
                        ),
                    )
                    .unwrap();
            }
            4 => at = Time(i64::MAX),
            5 => project.timeline.tracks[1].locked = true,
            6 => destination = TrackId(u64::MAX),
            _ => unreachable!(),
        }
        let before = project.clone();
        assert!(
            duplicate(&mut project, &[U64(a.0)], at, destination).is_err(),
            "reason {reason}"
        );
        assert_eq!(project, before, "reason {reason}");
    }
}
