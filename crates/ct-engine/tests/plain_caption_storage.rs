//! Generated in-memory metadata only. Counts this test thread's allocation traffic.
use ct_engine::captions::{plain_cues, static_output_omits_animation};
use ct_model::{Project, Time, captions::CaptionFade};

#[path = "plain_captions/allocation.rs"]
mod allocation;

fn metadata_heavy_project() -> Project {
    let mut project = Project::default();
    let id = project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_millis(1000), "small cue".into());
    let cue = project.timeline.captions.cue_mut(id).unwrap();
    cue.style.text.text = "unused text".repeat(100_000);
    cue.style.text.font = "unknown font".repeat(100_000);
    cue.settings = "unsupported setting ".repeat(100_000);
    cue.identifier = Some("imported identifier ".repeat(100_000));
    cue.fade = Some(CaptionFade::preset(Time::from_millis(1000)));
    project.timeline.captions.validate().unwrap();
    project
}

#[test]
fn plain_collector_does_not_clone_unrelated_caption_metadata() {
    let project = metadata_heavy_project();
    let (cues, bytes) =
        allocation::measure(|| plain_cues(&project, (Time::ZERO, Time::from_millis(1000))));
    assert_eq!(cues.len(), 1);
    assert_eq!(cues[0].text, "small cue");
    assert!(
        bytes < 64 * 1024,
        "plain output copied unrelated style/import data: {bytes} bytes"
    );
}

#[test]
fn static_notice_does_not_clone_unrelated_caption_metadata() {
    let project = metadata_heavy_project();
    let (notice, bytes) = allocation::measure(|| {
        static_output_omits_animation(&project, (Time::ZERO, Time::from_millis(1000)))
    });
    assert!(notice);
    assert!(
        bytes < 64 * 1024,
        "boolean notice copied unrelated style/import data: {bytes} bytes"
    );
    assert!(!static_output_omits_animation(
        &project,
        (Time::from_millis(1000), Time::from_millis(2000))
    ));
}
