//! Loader admission must not expose wrapped or panicking persisted clip clocks.
//! Fixtures are generated JSON metadata; no native media or user files are used.
use ct_model::{Clip, ClipSource, Group, MediaId, Project, ProjectError, Time};
use serde_json::Value;

const MIN: i64 = 705_600; // One millisecond, the existing minimum legal clip length.
const MAX: i64 = i64::MAX;

fn base(source: ClipSource, source_len: Option<Time>) -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                source,
                Time::ZERO,
                source_len,
            ),
        )
        .unwrap();
    project
}

fn color() -> Project {
    base(ClipSource::Color([31, 63, 127, 255]), None)
}

fn media() -> Project {
    base(
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Some(Time(MAX)),
    )
}

fn root_clip(json: &mut Value) -> &mut Value {
    &mut json["timeline"]["tracks"][0]["clips"][0]
}

fn encode(project: &Project) -> Value {
    // Generate a normal project first, then mutate only persisted JSON scalars.
    // Do not call unchecked clip arithmetic to construct a malformed fixture.
    serde_json::to_value(project).unwrap()
}

fn load_without_unwinding(json: &Value) -> Result<Project, ProjectError> {
    let text = serde_json::to_string(json).unwrap();
    if let Some(directory) = std::env::var_os("CT_TIME_LOAD_INPUTS") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("generated").replace("::", "-");
        let path = directory.join(format!("{name}.ctproj"));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap();
        std::io::Write::write_all(&mut file, text.as_bytes()).unwrap();
    }
    let owned = tempfile::tempdir().unwrap();
    let path = owned.path().join("generated-time-project.ctproj");
    std::fs::write(&path, text.as_bytes()).unwrap();
    // Exercise both existing public entrypoints even if the first one unwinds.
    let parsed = std::panic::catch_unwind(|| Project::from_json(&text, None));
    let loaded = std::panic::catch_unwind(|| Project::load(&path));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        text.as_bytes(),
        "load never changes source bytes"
    );
    let parsed = parsed
        .expect("Project::from_json must return a controlled result for persisted Time values");
    let loaded =
        loaded.expect("Project::load must return a controlled result for persisted Time values");
    assert_eq!(
        parsed.is_ok(),
        loaded.is_ok(),
        "memory and file admission agree"
    );
    if let (Ok(memory), Ok(file)) = (&parsed, &loaded) {
        assert_eq!(memory, file);
    }
    parsed
}

fn reject(json: &Value) {
    assert!(
        load_without_unwinding(json).is_err(),
        "an unrepresentable owning clip end must be rejected"
    );
}

fn assert_admitted_clock_is_representable(project: &Project) {
    for clip in project.timeline.clips_recursive() {
        let start = i128::from(clip.start.ticks());
        let duration = i128::from(clip.duration.ticks());
        assert!(start >= 0 && duration >= i128::from(MIN));
        assert!(
            start + duration <= i128::from(MAX),
            "admitted timeline end overflow"
        );
        // Literal wide arithmetic is independent of Speed::source_len's narrowing cast.
        let span = (duration * i128::from(clip.speed.ppm())).div_euclid(1_000_000);
        let source_in = i128::from(clip.source_in.ticks());
        assert!(
            (0..=i128::from(MAX)).contains(&span),
            "admitted source span overflow"
        );
        let end = source_in + span;
        assert!(
            (0..=i128::from(MAX)).contains(&end),
            "admitted source end overflow"
        );
        if let Some(length) = clip.source_len {
            assert!(
                end <= i128::from(length.ticks()),
                "admitted source reads past its declared length"
            );
        }
        assert_eq!(i128::from(clip.source_out().ticks()), end);
    }
}

#[test]
fn lone_color_with_end_one_tick_past_max_is_rejected_without_unwinding() {
    let mut json = encode(&color());
    root_clip(&mut json)["start"] = (MAX - MIN + 1).into();
    root_clip(&mut json)["duration"] = MIN.into();
    reject(&json);
}

#[test]
fn adjacent_visual_pair_checks_end_before_transition_fitting() {
    let mut project = color();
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
    let mut json = encode(&project);
    let clips = &mut json["timeline"]["tracks"][0]["clips"];
    clips[0]["start"] = (MAX - 2 * MIN).into();
    clips[0]["duration"] = (2 * MIN + 1).into();
    clips[1]["start"] = (MAX - MIN).into();
    clips[1]["duration"] = MIN.into();
    // No transition is enabled. The existing pairing scan still visits both clips.
    reject(&json);
}

#[test]
fn trimmed_out_nested_child_still_rejects_an_unrepresentable_own_end() {
    let child = color().timeline;
    let project = base(
        ClipSource::Group(Box::new(Group::new(child))),
        Some(Time::from_millis(1000)),
    );
    let mut json = encode(&project);
    let child = &mut root_clip(&mut json)["source"]["Group"]["timeline"]["tracks"][0]["clips"][0];
    child["start"] = (MAX - MIN + 1).into();
    child["duration"] = MIN.into();
    reject(&json);
}

#[test]
fn source_addition_overflow_is_controlled_before_or_during_legacy_repair() {
    let mut json = encode(&media());
    root_clip(&mut json)["duration"] = MIN.into();
    root_clip(&mut json)["source_in"] = (MAX - MIN + 1).into();
    // Existing load policy repairs ordinary overlong source spans. A controlled
    // refusal or a safely repaired clock is valid; a panic or wrapped admission is not.
    if let Ok(project) = load_without_unwinding(&json) {
        assert_admitted_clock_is_representable(&project);
    }
}

#[test]
fn speed_span_narrowing_cannot_admit_a_wrapped_source_clock() {
    let mut json = encode(&media());
    root_clip(&mut json)["duration"] = (MAX / 10 + 1).into();
    root_clip(&mut json)["speed"] = 10.into();
    // Exact mathematical source span is 9_223_372_036_854_775_810: MAX + 3.
    if let Ok(project) = load_without_unwinding(&json) {
        assert_admitted_clock_is_representable(&project);
    }
}

#[test]
fn exact_max_exclusive_end_remains_a_legal_unchanged_color_clock() {
    let mut json = encode(&color());
    root_clip(&mut json)["start"] = (MAX - MIN).into();
    root_clip(&mut json)["duration"] = MIN.into();
    let project = load_without_unwinding(&json).expect("a representable exact-MAX end stays legal");
    let clip = &project.timeline.tracks[0].clips[0];
    assert_eq!(
        (clip.start, clip.duration, clip.end()),
        (Time(MAX - MIN), Time(MIN), Time(MAX))
    );
    assert!(clip.contains(Time(MAX - 1)));
    assert!(!clip.contains(Time(MAX)));
    assert_eq!(project.timeline.end(), Time(MAX));
    let roundtrip = Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
    assert_eq!(roundtrip, project);
}

#[test]
fn ordinary_overlong_source_retains_the_existing_exact_repair_policy() {
    let mut json = encode(&media());
    root_clip(&mut json)["duration"] = Time::from_millis(2000).ticks().into();
    root_clip(&mut json)["source_in"] = Time::from_millis(9000).ticks().into();
    root_clip(&mut json)["source_len"] = Time::from_millis(10000).ticks().into();
    let project =
        load_without_unwinding(&json).expect("ordinary legacy source repair remains available");
    let clip = &project.timeline.tracks[0].clips[0];
    assert_eq!(
        (clip.start, clip.duration, clip.source_in, clip.source_out()),
        (
            Time::ZERO,
            Time::from_millis(1000),
            Time::from_millis(9000),
            Time::from_millis(10000)
        )
    );
    assert_admitted_clock_is_representable(&project);
    assert!(
        project.media.is_empty(),
        "ordinary loading still preserves an unresolved source reference"
    );
}
