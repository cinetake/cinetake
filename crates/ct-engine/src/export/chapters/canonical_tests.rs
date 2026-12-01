use super::*;
use ct_model::{Clip, ClipSource, FrameRate, Group, Speed, Timeline};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn rows(chapters: &[Chapter]) -> Vec<(Time, Time, &str)> {
    chapters
        .iter()
        .map(|chapter| (chapter.start, chapter.end, chapter.title.as_str()))
        .collect()
}

#[test]
fn nested_source_clocks_coalesce_and_use_only_the_empty_title_fallback() {
    let mut child = Timeline::with_tracks(1);
    let child_clip = child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(9_000),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    child
        .add_clip_marker(child_clip, ms(4_000), "Clip α")
        .unwrap();
    child.add_marker(ms(2_999), "Trimmed before source-in");
    child.add_marker(ms(3_000), "Before export start");
    child.add_marker(ms(4_000), "Child Б");
    child.add_marker(ms(6_000), "");
    child.add_marker(ms(6_500), "At export end");
    let mut wrapper = Clip::new(
        ms(2_000),
        ms(3_000),
        ClipSource::Group(Box::new(Group::new(child))),
        ms(3_000),
        Some(ms(9_000)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let mut project = Project::default();
    project.settings.frame_rate = FrameRate::new(30_000, 1_001);
    let wrapper_id = project.timeline.insert_clip(0, wrapper).unwrap();
    project
        .timeline
        .add_clip_marker(wrapper_id, ms(2_500), "Wrapper é")
        .unwrap();
    project.timeline.add_marker(ms(2_500), "Clip α");
    project.timeline.tracks[0].hidden = true;
    project.timeline.tracks[0].muted = true;
    project.timeline.validate().unwrap();
    assert_eq!(
        project.timeline.tracks[0].clips[0].markers[0].source_time,
        ms(4_000)
    );

    let mut fallback_calls = Vec::new();
    let chapters = crate::export::collect_chapters(&project, (ms(2_250), ms(3_750)), |number| {
        fallback_calls.push(number);
        format!("Kapitel {number}")
    });

    // Source 4 s becomes root 2.5 s; source 6 s becomes root 3.5 s.
    // Export begins at 2.25 s. These literals do not call the resolver again.
    assert_eq!(
        rows(&chapters),
        vec![
            (ms(250), ms(1_250), "Clip α · Wrapper é · Child Б"),
            (ms(1_250), ms(1_500), "Kapitel 2"),
        ]
    );
    assert_eq!(fallback_calls, vec![2]);
}

#[test]
fn duplicate_empty_points_do_not_override_a_named_title_or_renumber_fallbacks() {
    let mut project = Project::default();
    for (time, title) in [
        (1_000, ""),
        (1_000, "Named"),
        (1_000, "Named"),
        (2_000, ""),
        (2_000, ""),
        (3_000, "  "),
        (3_500, "</script> & \"Б\""),
    ] {
        project.timeline.add_marker(ms(time), title);
    }
    let mut calls = Vec::new();
    let chapters = crate::export::collect_chapters(&project, (ms(500), ms(4_000)), |number| {
        calls.push(number);
        format!("Capítulo {number}")
    });
    assert_eq!(
        rows(&chapters),
        vec![
            (ms(500), ms(1_500), "Named"),
            (ms(1_500), ms(2_500), "Capítulo 2"),
            (ms(2_500), ms(3_000), "  "),
            (ms(3_000), ms(3_500), "</script> & \"Б\""),
        ]
    );
    assert_eq!(calls, vec![2]);
}

#[test]
fn integer_ticks_and_half_open_boundaries_do_not_follow_the_video_frame_grid() {
    let mut project = Project::default();
    project.settings.frame_rate = FrameRate::new(24_000, 1_001);
    for (tick, label) in [
        (10, "Before"),
        (11, ""),
        (12, "Next"),
        (20, "Last"),
        (21, "After"),
    ] {
        project.timeline.add_marker(Time(tick), label);
    }
    let mut calls = Vec::new();
    let chapters = crate::export::collect_chapters(&project, (Time(11), Time(21)), |number| {
        calls.push(number);
        format!("Глава {number}")
    });
    assert_eq!(
        rows(&chapters),
        vec![
            (Time(0), Time(1), "Глава 1"),
            (Time(1), Time(9), "Next"),
            (Time(9), Time(10), "Last"),
        ]
    );
    assert_eq!(calls, vec![1]);
}

#[test]
fn invalid_empty_and_outside_ranges_do_not_invoke_fallback() {
    let mut project = Project::default();
    project.timeline.add_marker(Time(0), "");
    project.timeline.add_marker(Time(1), "");
    for range in [
        (Time(-1), Time(2)),
        (Time(2), Time(1)),
        (Time(1), Time(1)),
        (Time(2), Time(3)),
    ] {
        let chapters =
            crate::export::collect_chapters(&project, range, |_| panic!("no admitted point"));
        assert!(chapters.is_empty(), "unexpected chapters for {range:?}");
    }
    assert!(
        crate::export::collect_chapters(&Project::default(), (Time::ZERO, Time::MAX), |_| {
            panic!("an empty timeline has no fallback")
        })
        .is_empty()
    );
}

#[test]
fn nonnegative_extreme_times_rebase_without_float_or_overflow() {
    let mut project = Project::default();
    project.timeline.add_marker(Time(i64::MAX - 5), "One");
    project.timeline.add_marker(Time(i64::MAX - 1), "Two");
    let chapters =
        crate::export::collect_chapters(&project, (Time(i64::MAX - 6), Time::MAX), |_| {
            panic!("both titles are present")
        });
    assert_eq!(
        rows(&chapters),
        vec![(Time(1), Time(5), "One"), (Time(5), Time(6), "Two")]
    );
}

#[test]
fn native_english_fallback_remains_independent_of_localized_callers() {
    let mut project = Project::default();
    project.timeline.add_marker(ms(1_000), "");
    project.timeline.add_marker(ms(2_000), "Named");
    project.timeline.add_marker(ms(3_000), "");
    let range = (ms(500), ms(4_000));
    // This legacy wrapper is the actual native mux collector.
    assert_eq!(
        rows(&collect(&project, range)),
        vec![
            (ms(500), ms(1_500), "Chapter 1"),
            (ms(1_500), ms(2_500), "Named"),
            (ms(2_500), ms(3_500), "Chapter 3"),
        ]
    );
    let localized =
        crate::export::collect_chapters(&project, range, |number| format!("Capítulo {number}"));
    assert_eq!(
        rows(&localized),
        vec![
            (ms(500), ms(1_500), "Capítulo 1"),
            (ms(1_500), ms(2_500), "Named"),
            (ms(2_500), ms(3_500), "Capítulo 3"),
        ]
    );
    assert_eq!(collect(&project, range)[0].title, "Chapter 1");
}
