use super::*;
use support::ms;

#[test]
fn public_html_profile_accepts_soft_and_keeps_its_descriptive_mode() {
    let directory = tempfile::tempdir().unwrap();
    let project = support::project();
    let job = build_job(
        &project,
        &support::options(),
        directory.path().join("soft.zip"),
        "Soft",
        Language::English,
    )
    .expect("HTML browser Soft is a supported delivery");
    assert_eq!(job.render_job().captions, CaptionExport::Soft);
    assert!(fixture::names(directory.path()).is_empty());
    let mut options = support::options();
    options.captions = CaptionExport::Ass;
    assert!(matches!(
        build_job(
            &project,
            &options,
            directory.path().join("ass.zip"),
            "ASS",
            Language::English
        ),
        Err(HtmlError::UnsupportedProfile)
    ));
}

#[test]
fn document_uses_literal_root_clocks_canonical_order_and_escaped_display_text() {
    let directory = tempfile::tempdir().unwrap();
    let project = support::project();
    let before = project.clone();
    let job = support::soft_job(&project, directory.path());
    let html = document::build(&project, &job).unwrap().html;
    let expected = [
        "<span data-caption-start=\"0\" data-caption-end=\"1\">A earlier and longer</span>",
        "<span data-caption-start=\"0\" data-caption-end=\"0.5\">B later and shorter</span>",
        "<span data-caption-start=\"0\" data-caption-end=\"0.5\">Child Б &amp; &lt;b&gt;literal&lt;/b&gt;\n&lt;/template&gt;&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;</span>",
        "<span data-caption-start=\"1.25\" data-caption-end=\"1.5\">right</span>",
    ];
    let offsets: Vec<_> = expected
        .iter()
        .map(|cue| html.find(cue).expect(cue))
        .collect();
    assert!(
        offsets.windows(2).all(|pair| pair[0] < pair[1]),
        "clip only after canonical root ordering"
    );
    assert_eq!(html.matches("data-caption-start=").count(), 4);
    assert!(html.contains("<template id=\"caption-cues\">"));
    assert!(html.contains("id=\"captions-toggle\""));
    assert!(html.contains("aria-pressed=\"true\""));
    assert!(html.contains("id=\"captions-unsupported\""));
    assert!(!html.contains("touching left") && !html.contains("touching end"));
    assert!(!html.contains("<script>alert"));
    assert_eq!(html.matches("<script ").count(), 1);
    assert_eq!(
        html.matches("data-start=").count(),
        2,
        "TOC remains independent"
    );
    assert_eq!(project, before);
}

#[test]
fn soft_empty_off_and_burn_have_no_empty_track_or_toggle_and_toc_is_independent() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = support::project();
    let mut job = support::soft_job(&project, directory.path());
    job.video.chapters = false;
    let html = document::build(&project, &job).unwrap().html;
    assert!(html.contains("id=\"caption-cues\""));
    assert!(!html.contains("<nav"));
    for mode in [CaptionExport::Off, CaptionExport::BurnIn] {
        job.video.captions = mode;
        let html = document::build(&project, &job).unwrap().html;
        assert!(!html.contains("caption-cues") && !html.contains("captions-toggle"));
    }
    project.timeline.captions.cues.clear();
    let ct_model::ClipSource::Group(group) = &mut project.timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    group.timeline.captions.cues.clear();
    job.video.captions = CaptionExport::Soft;
    job.video.chapters = true;
    let html = document::build(&project, &job).unwrap().html;
    assert!(!html.contains("caption-cues") && !html.contains("captions-toggle"));
    assert!(html.contains("<nav"));
}

#[test]
fn submillisecond_cues_are_not_quantized_by_a_subtitle_file_roundtrip() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = fixture::project();
    let id = project
        .timeline
        .captions
        .add(ms(1600), ms(1601), "tiny".into());
    let cue = project.timeline.captions.cue_mut(id).unwrap();
    cue.start = ms(1500) + Time::from_rational(1, 1, 10_000);
    cue.end = ms(1500) + Time::from_rational(2, 1, 10_000);
    let job = support::soft_job(&project, directory.path());
    let html = document::build(&project, &job).unwrap().html;
    assert!(html.contains("data-caption-start=\"0.0001\" data-caption-end=\"0.0002\">tiny"));
}
