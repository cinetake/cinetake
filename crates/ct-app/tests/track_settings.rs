use ct_app::{scoped_editor::ScopedEditor, ui::track_settings::Draft};
use ct_model::{Clip, ClipSource, Project, Time};

#[test]
fn track_metadata_is_one_undo_and_does_not_change_even_locked_content() {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([255; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.tracks[0].locked = true;
    let before = project.clone();
    let mut draft = Draft::from_track(&project.timeline.tracks[0], Vec::new());
    draft.name = "  Narration / Голос  ".into();
    draft.height = 144;
    let mut editor = ScopedEditor::new(project);
    editor
        .apply("Track properties", |p| draft.apply(p))
        .unwrap();
    let track = &editor.project().timeline.tracks[0];
    assert_eq!(track.name.as_deref(), Some("Narration / Голос"));
    assert_eq!(track.display_height(), 144.0);
    assert_eq!(track.clips, before.timeline.tracks[0].clips);
    assert!(track.locked);
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(!editor.can_undo());
}

#[test]
fn stale_track_dialog_cannot_modify_a_different_track() {
    let mut project = Project::default();
    let mut draft = Draft::from_track(&project.timeline.tracks[0], Vec::new());
    draft.name = "Changed".into();
    project.timeline.tracks.remove(0);
    let before = project.clone();
    assert!(draft.apply(&mut project).is_err());
    assert_eq!(project, before);
}
