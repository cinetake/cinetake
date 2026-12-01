use super::*;
use support::ms;

#[test]
fn hidden_raw_caption_bytes_are_admitted_for_soft_only_before_staging() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = support::project();
    project.timeline.tracks[0].hidden = true;
    let ct_model::ClipSource::Group(group) = &mut project.timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    group.timeline.captions.cues[0].text = "x".repeat(1024 * 1024 + 1);
    let mut options = support::options();
    options.chapters = false;
    let parent = directory.path().join("uncreated");
    assert!(matches!(
        build_job(
            &project,
            &options,
            parent.join("soft.zip"),
            "T",
            Language::English
        ),
        Err(HtmlError::MetadataLimit)
    ));
    for mode in [CaptionExport::Off, CaptionExport::BurnIn] {
        options.captions = mode;
        let job = build_job(
            &project,
            &options,
            parent.join("ordinary.zip"),
            "T",
            Language::English,
        )
        .unwrap();
        assert!(
            !document::build(&project, &job)
                .unwrap()
                .html
                .contains("caption-cues")
        );
    }
    assert!(!parent.exists());
}

#[test]
fn raw_caption_count_includes_hidden_children_and_accepts_the_exact_bound() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = fixture::project();
    let id = project
        .timeline
        .captions
        .add(ms(1600), ms(1700), String::new());
    let template = project.timeline.captions.cue(id).unwrap().clone();
    project.timeline.captions.cues = (0..10_000)
        .map(|index| {
            let mut cue = template.clone();
            cue.id = ct_model::captions::CaptionId(index);
            cue
        })
        .collect();
    let options = support::options();
    assert!(
        build_job(
            &project,
            &options,
            directory.path().join("at-bound.zip"),
            "T",
            Language::English
        )
        .is_ok()
    );
    let ct_model::ClipSource::Group(group) = &mut project.timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    group
        .timeline
        .captions
        .add(Time::ZERO, ms(100), "hidden, trimmed".into());
    project.timeline.tracks[0].hidden = true;
    assert!(matches!(
        build_job(
            &project,
            &options,
            directory.path().join("over-bound.zip"),
            "T",
            Language::English
        ),
        Err(HtmlError::MetadataLimit)
    ));
    assert!(fixture::names(directory.path()).is_empty());
}

#[test]
fn escaped_caption_budget_and_changed_run_project_are_rechecked_before_staging() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = fixture::project();
    project
        .timeline
        .captions
        .add(ms(1500), ms(2000), "&".repeat(900_000));
    let parent = directory.path().join("uncreated");
    let job = support::soft_job(&project, &parent);
    let result = publish::run_using(
        &project,
        &job,
        &AtomicBool::new(false),
        &mut |_| {},
        |_, _, _, _| panic!("escaped caption admission must precede render"),
        |_, _, _, _, _| panic!("no ZIP before valid caption document"),
    );
    assert!(matches!(result, Err(HtmlError::MetadataLimit)));
    assert!(!parent.exists());
    project.timeline.captions.cues[0].text = "x".repeat(1024 * 1024 + 1);
    let result = publish::run_using(
        &project,
        &job,
        &AtomicBool::new(false),
        &mut |_| {},
        |_, _, _, _| panic!("changed run project must repeat raw admission"),
        |_, _, _, _, _| panic!("no ZIP after changed-project refusal"),
    );
    assert!(matches!(result, Err(HtmlError::MetadataLimit)));
    assert!(!parent.exists());
}

#[test]
fn collapsed_browser_interval_is_an_error_but_exact_rebasing_can_recover_it() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = fixture::project();
    let id = project
        .timeline
        .captions
        .add(Time::ZERO, ms(1), "far future".into());
    let cue = project.timeline.captions.cue_mut(id).unwrap();
    cue.start = Time(i64::MAX - 2);
    cue.end = Time(i64::MAX - 1);
    assert_eq!(
        cue.start.as_seconds(),
        cue.end.as_seconds(),
        "fixture actually collapses in binary64"
    );
    project.timeline.captions.validate().unwrap();
    let parent = directory.path().join("uncreated");
    let mut job = support::soft_job(&project, &parent);
    job.video.chapters = false;
    job.video.range = (Time::ZERO, Time::MAX);
    let result = publish::run_using(
        &project,
        &job,
        &AtomicBool::new(false),
        &mut |_| {},
        |_, _, _, _| panic!("unrepresentable interval must precede render"),
        |_, _, _, _, _| panic!("unrepresentable interval must precede ZIP"),
    );
    let error = result.expect_err("collapsed browser interval must not be silently lost");
    // Uses only the old public error surface so this test compiles before the
    // new variant exists; its precise variant is still required at runtime.
    assert_eq!(format!("{error:?}"), "CaptionTime");
    assert!(!parent.exists());
    job.video.range = (Time(i64::MAX - 10), Time::MAX);
    let html = document::build(&project, &job).unwrap().html;
    assert!(html.contains("far future</span>"));
    assert_eq!(html.matches("data-caption-start=").count(), 1);
}
