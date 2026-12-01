//! Quick layout changes geometry and style without retiming recorded streams.

use ct_app::quick_layout::{self, Aspect, CameraShape, FrameStyle, LayoutOptions};
use ct_model::{Clip, ClipSource, Project, Time};

fn fixture() -> (Project, ct_model::ClipId, ct_model::ClipId) {
    let mut project = Project::default();
    let mut clip = Clip::new(
        Time::from_seconds(3.0),
        Time::from_seconds(8.0),
        ClipSource::Color([180, 80, 40, 255]),
        Time::from_seconds(2.0),
        None,
    );
    clip.link = Some(project.timeline.new_link_id());
    let screen = project.timeline.insert_clip(0, clip.clone()).unwrap();
    let camera = project.timeline.insert_clip(1, clip).unwrap();
    (project, screen, camera)
}

#[test]
fn portrait_layout_keeps_recording_clock_links_and_undo_atomic() {
    let (project, screen, camera) = fixture();
    let options = LayoutOptions {
        aspect: Aspect::Portrait,
        frame: FrameStyle::Soft,
        camera_shape: CameraShape::Circle,
        padding: 0.08,
        ..LayoutOptions::from_project(&project)
    };
    let mut editor = ct_model::Editor::new(project.clone());
    editor
        .apply("Quick layout", |p| {
            quick_layout::apply(p, screen, Some(camera), &options)
        })
        .unwrap();
    assert_eq!(editor.project().settings.canvas, [1080, 1920]);
    for id in [screen, camera] {
        let before = project.timeline.clip(id).unwrap();
        let after = editor.project().timeline.clip(id).unwrap();
        assert_eq!(
            (after.start, after.duration, after.source_in, after.link),
            (before.start, before.duration, before.source_in, before.link)
        );
    }
    let camera = editor.project().timeline.clip(camera).unwrap();
    assert_eq!(
        camera.effects.mask.unwrap().shape,
        ct_model::effects::MaskShape::Ellipse
    );
    assert!(camera.transform.scale.value > 0.0);
    assert!(
        editor
            .project()
            .timeline
            .clip(screen)
            .unwrap()
            .effects
            .shadow
            .is_some()
    );
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
    assert!(!editor.can_undo());
}

#[test]
fn invalid_or_locked_layout_is_atomic_and_unrelated_clips_stay_unchanged() {
    let (mut project, screen, camera) = fixture();
    let before = project.clone();
    let mut options = LayoutOptions::from_project(&project);
    options.padding = f32::NAN;
    assert!(quick_layout::apply(&mut project, screen, Some(camera), &options).is_err());
    assert_eq!(project, before);
    options.padding = 0.1;
    project.timeline.tracks[1].locked = true;
    let locked = project.clone();
    assert!(quick_layout::apply(&mut project, screen, Some(camera), &options).is_err());
    assert_eq!(project, locked);
    project.timeline.tracks[1].locked = false;
    quick_layout::apply(&mut project, screen, None, &options).unwrap();
    assert_eq!(project.timeline.clip(camera), before.timeline.clip(camera));
    assert!(project.timeline.clip(screen).unwrap().transform.scale.value < 1.0);
}
