//! Additional public-API admission controls for persisted clip clocks.
//! Generated metadata only; independent wide integer assertions; no native media.
use ct_model::{Clip, ClipSource, MediaId, Project, ProjectError, Speed, Time, Timeline};
use serde_json::Value;

const MIN: i64 = 705_600;
const MAX: i64 = i64::MAX;

fn color_project(two: bool) -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([31, 63, 127, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    if two {
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_millis(2000),
                    Time::from_millis(1000),
                    ClipSource::Color([255, 0, 0, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
    }
    project
}

fn load_without_unwinding(json: &Value) -> Result<Project, ProjectError> {
    let text = serde_json::to_string(json).unwrap();
    let owned = tempfile::tempdir().unwrap();
    let path = owned.path().join("generated-edge-project.ctproj");
    std::fs::write(&path, text.as_bytes()).unwrap();
    let memory = std::panic::catch_unwind(|| Project::from_json(&text, None));
    let file = std::panic::catch_unwind(|| Project::load(&path));
    assert_eq!(std::fs::read(&path).unwrap(), text.as_bytes());
    let memory = memory.expect("memory load must return a controlled timing result");
    let file = file.expect("file load must return a controlled timing result");
    assert_eq!(memory.is_ok(), file.is_ok());
    if let (Ok(a), Ok(b)) = (&memory, &file) {
        assert_eq!(a, b);
    }
    memory
}

fn validate_without_unwinding(timeline: &Timeline) -> Result<(), String> {
    std::panic::catch_unwind(|| timeline.validate())
        .expect("direct Timeline::validate must return a controlled timing result")
}

fn assert_clock(clip: &Clip, start: i64, duration: i64, source_in: i64, source_out: i64) {
    assert_eq!(
        (
            clip.start.ticks(),
            clip.duration.ticks(),
            clip.source_in.ticks()
        ),
        (start, duration, source_in)
    );
    let end = i128::from(start) + i128::from(duration);
    assert!((0..=i128::from(MAX)).contains(&end));
    assert_eq!(i128::from(clip.end().ticks()), end);
    let span = (i128::from(duration) * i128::from(clip.speed.ppm())).div_euclid(1_000_000);
    assert!((0..=i128::from(MAX)).contains(&span));
    assert_eq!(i128::from(source_in) + span, i128::from(source_out));
    assert_eq!(clip.source_out().ticks(), source_out);
}

#[test]
fn unsupported_large_color_speed_is_normalized_before_source_span_admission() {
    let mut json = serde_json::to_value(color_project(false)).unwrap();
    let clip = &mut json["timeline"]["tracks"][0]["clips"][0];
    clip["duration"] = MAX.into();
    clip["speed"] = 10.into();
    let project = load_without_unwinding(&json)
        .expect("unsupported Color speed retains legacy normalization");
    let clip = &project.timeline.tracks[0].clips[0];
    assert_eq!(clip.speed, Speed::NORMAL);
    assert_clock(clip, 0, MAX, 0, MAX);
}

#[test]
fn repaired_magnetic_track_rejects_a_cumulative_end_past_max() {
    let mut json = serde_json::to_value(color_project(true)).unwrap();
    let track = &mut json["timeline"]["tracks"][0];
    track["magnetic"] = true.into();
    for index in 0..2 {
        track["clips"][index]["start"] = 0.into();
        track["clips"][index]["duration"] = (MAX / 2 + 1).into();
    }
    // This existing normalization triggers magnetic compacting. Each old own end
    // fits, but the two repaired adjacent durations sum to MAX + 1.
    track["clips"][0]["speed"] = 2.into();
    assert_eq!(i128::from(MAX / 2 + 1) * 2, i128::from(MAX) + 1);
    assert!(
        load_without_unwinding(&json).is_err(),
        "unrepresentable magnetic accumulation must be refused"
    );
}

#[test]
fn repaired_magnetic_track_retains_an_exact_max_cumulative_end() {
    let mut json = serde_json::to_value(color_project(true)).unwrap();
    let track = &mut json["timeline"]["tracks"][0];
    track["magnetic"] = true.into();
    track["clips"][0]["start"] = 0.into();
    track["clips"][0]["duration"] = (MAX - MIN).into();
    track["clips"][0]["speed"] = 2.into();
    track["clips"][1]["start"] = 0.into();
    track["clips"][1]["duration"] = MIN.into();
    let project = load_without_unwinding(&json)
        .expect("representable legacy magnetic compacting stays available");
    let track = &project.timeline.tracks[0];
    assert!(track.magnetic);
    assert_eq!(track.clips[0].speed, Speed::NORMAL);
    assert_clock(&track.clips[0], 0, MAX - MIN, 0, MAX - MIN);
    assert_clock(&track.clips[1], MAX - MIN, MIN, 0, MIN);
    assert_eq!(project.timeline.end(), Time(MAX));
}

#[test]
fn direct_validation_rejects_an_unrepresentable_lone_end() {
    let mut project = color_project(false);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.start = Time(MAX - MIN + 1);
    clip.duration = Time(MIN);
    assert!(validate_without_unwinding(&project.timeline).is_err());
}

#[test]
fn direct_validation_checks_own_end_before_overlapping_pair_scan() {
    let mut project = color_project(true);
    let clips = &mut project.timeline.tracks[0].clips;
    clips[0].start = Time(MAX - 2 * MIN);
    clips[0].duration = Time(2 * MIN + 1);
    clips[1].start = Time(MAX - MIN);
    clips[1].duration = Time(MIN);
    assert!(validate_without_unwinding(&project.timeline).is_err());
}

#[test]
fn near_max_source_uses_existing_minimum_duration_shift_repair() {
    let mut project = color_project(false);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    clip.source_len = Some(Time(MAX));
    let mut json = serde_json::to_value(project).unwrap();
    let clip = &mut json["timeline"]["tracks"][0]["clips"][0];
    clip["duration"] = MIN.into();
    clip["source_in"] = (MAX - MIN + 1).into();
    let project = load_without_unwinding(&json)
        .expect("the existing minimum-duration shift repair fits exactly");
    let clip = &project.timeline.tracks[0].clips[0];
    assert_clock(clip, 0, MIN, MAX - MIN, MAX);
    assert_eq!(clip.source_len, Some(Time(MAX)));
    assert!(project.media.is_empty());
}

#[test]
fn representable_slow_media_clock_is_not_rejected_by_an_oversized_unused_capacity() {
    let mut project = color_project(false);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    clip.source_len = Some(Time(MAX));
    let mut json = serde_json::to_value(project).unwrap();
    let clip = &mut json["timeline"]["tracks"][0]["clips"][0];
    clip["duration"] = MAX.into();
    clip["speed"] = serde_json::json!(0.1);
    let project =
        load_without_unwinding(&json).expect("actual slow media source span is representable");
    let clip = &project.timeline.tracks[0].clips[0];
    assert_eq!(clip.speed, Speed::MIN);
    assert_clock(clip, 0, MAX, 0, MAX / 10);
    assert_eq!(clip.source_len, Some(Time(MAX)));
}

#[test]
fn legacy_source_shortening_can_repair_an_initially_unrepresentable_own_end() {
    let mut project = color_project(false);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    clip.source_len = Some(Time(MIN));
    let mut json = serde_json::to_value(project).unwrap();
    let clip = &mut json["timeline"]["tracks"][0]["clips"][0];
    clip["start"] = (MAX - MIN).into();
    clip["duration"] = (2 * MIN).into();
    assert_eq!(
        i128::from(MAX - MIN) + i128::from(2 * MIN),
        i128::from(MAX) + i128::from(MIN)
    );
    let project = load_without_unwinding(&json)
        .expect("existing source shortening must precede final owning-end admission");
    let clip = &project.timeline.tracks[0].clips[0];
    assert_clock(clip, MAX - MIN, MIN, 0, MIN);
    assert_eq!(clip.source_len, Some(Time(MIN)));
    assert!(!project.timeline.tracks[0].magnetic);
    assert_eq!(project.timeline.end(), Time(MAX));
}

#[test]
fn repaired_magnetic_compaction_can_replace_an_initially_unrepresentable_own_end() {
    let mut json = serde_json::to_value(color_project(false)).unwrap();
    let track = &mut json["timeline"]["tracks"][0];
    track["magnetic"] = true.into();
    let clip = &mut track["clips"][0];
    clip["start"] = (MAX - MIN + 1).into();
    clip["duration"] = MIN.into();
    clip["speed"] = 2.into();
    assert_eq!(
        i128::from(MAX - MIN + 1) + i128::from(MIN),
        i128::from(MAX) + 1
    );
    let project = load_without_unwinding(&json)
        .expect("existing repaired magnetic repositioning must precede final owning-end admission");
    let track = &project.timeline.tracks[0];
    assert!(track.magnetic);
    assert_eq!(track.clips[0].speed, Speed::NORMAL);
    assert_clock(&track.clips[0], 0, MIN, 0, MIN);
    assert_eq!(project.timeline.end(), Time(MIN));
}

#[test]
fn cancelling_source_offset_cannot_hide_an_unrepresentable_span() {
    let mut project = color_project(false);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    clip.source_len = Some(Time(MAX));
    let mut json = serde_json::to_value(project).unwrap();
    let clip = &mut json["timeline"]["tracks"][0]["clips"][0];
    clip["duration"] = (MAX / 10 + 1).into();
    clip["speed"] = 10.into();
    clip["source_in"] = (-3).into();
    let span = i128::from(MAX / 10 + 1) * 10;
    assert_eq!(span, i128::from(MAX) + 3);
    assert_eq!(-3 + span, i128::from(MAX));
    assert!(
        load_without_unwinding(&json).is_err(),
        "a representable source end cannot authorize an unrepresentable source span"
    );
}

#[test]
fn representable_negative_media_source_in_retains_existing_admission() {
    let mut project = color_project(false);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    clip.source_len = Some(Time(MIN));
    let mut json = serde_json::to_value(project).unwrap();
    let clip = &mut json["timeline"]["tracks"][0]["clips"][0];
    clip["duration"] = (2 * MIN).into();
    clip["source_in"] = (-MIN).into();
    let project = load_without_unwinding(&json)
        .expect("representable negative Media source_in is not blanket-rejected");
    let clip = &project.timeline.tracks[0].clips[0];
    assert_eq!(clip.speed, Speed::NORMAL);
    assert_clock(clip, 0, 2 * MIN, -MIN, MIN);
    assert_eq!(clip.source_len, Some(Time(MIN)));
    assert!(project.media.is_empty());
}

#[test]
fn unbounded_media_source_end_is_checked_independently_of_its_span() {
    let mut project = color_project(false);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    assert!(clip.source_len.is_none());
    let mut json = serde_json::to_value(project).unwrap();
    let clip = &mut json["timeline"]["tracks"][0]["clips"][0];
    clip["duration"] = MIN.into();
    clip["source_in"] = MAX.into();
    assert_eq!(i128::from(MAX) + i128::from(MIN), i128::from(MAX) + 705_600);
    assert!(
        load_without_unwinding(&json).is_err(),
        "source_len=None must not bypass final source-end representability"
    );
}

#[test]
fn unbounded_media_source_end_at_exact_max_remains_unchanged() {
    let mut project = color_project(false);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    assert!(clip.source_len.is_none());
    let mut json = serde_json::to_value(project).unwrap();
    let clip = &mut json["timeline"]["tracks"][0]["clips"][0];
    clip["duration"] = MIN.into();
    clip["source_in"] = (MAX - MIN).into();
    let project = load_without_unwinding(&json)
        .expect("an exact-MAX source end without a declared source length remains legal");
    let clip = &project.timeline.tracks[0].clips[0];
    assert_eq!(clip.speed, Speed::NORMAL);
    assert_clock(clip, 0, MIN, MAX - MIN, MAX);
    assert!(clip.source_len.is_none());
    assert!(project.media.is_empty());
}
