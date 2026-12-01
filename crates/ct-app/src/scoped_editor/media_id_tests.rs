//! Direct focused-owner allocation: no library reservation shortcut or app worker.
use super::*;
use ct_model::{Clip, ClipSource, EditResult, Group, MediaId, Time, Timeline};

#[test]
fn focused_model_allocation_reserves_unresolved_root_media_before_projection() {
    let mut project = Project::default();
    let source = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([23, 47, 71, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::from_seconds(4.0),
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    let before_bytes = project.to_json(None).unwrap();
    let before = Project::from_json(&before_bytes, None).unwrap();
    assert!(
        before.validate_media_references().is_err(),
        "the root source deliberately remains unresolved"
    );
    let outside = before.timeline.clip(source).unwrap().clone();
    let mut editor = ScopedEditor::new(before.clone());
    assert!(editor.focus(vec![group]));
    assert!(editor.project().media.is_empty());
    assert!(
        editor
            .project()
            .timeline
            .clips_recursive()
            .iter()
            .all(|clip| clip.source.media_id().is_none()),
        "the focused visible timeline contains no reference to root media 1"
    );
    assert!(!editor.is_dirty() && !editor.can_undo());
    let id = editor
        .apply("Reserve focused media", |view| -> EditResult<_> {
            Ok(view.new_media_id())
        })
        .unwrap();
    assert_eq!(
        id,
        MediaId(2),
        "focused projection must exclude unresolved root owner 1 without the library handoff"
    );
    assert_eq!(editor.path(), &[group]);
    assert_eq!(editor.root_project().timeline, before.timeline);
    assert_eq!(editor.root_project().timeline.clip(source), Some(&outside));
    assert!(editor.root_project().media.is_empty());
    assert!(editor.root_project().media(MediaId(1)).is_none());
    assert_eq!(editor.undo_id(), Some(1));
    assert!(!editor.can_redo());
    let after = editor.root_project().to_json(None).unwrap();
    let mut expected: serde_json::Value = serde_json::from_str(&before_bytes).unwrap();
    expected["next_media_id"] = 2u64.into();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&after).unwrap(),
        expected,
        "only the existing serialized media cursor changes for this reservation command"
    );
    assert!(editor.undo());
    assert_eq!(editor.root_project().to_json(None).unwrap(), before_bytes);
    assert_eq!(editor.path(), &[group]);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.root_project().to_json(None).unwrap(), after);
    assert_eq!(editor.path(), &[group]);
    assert!(!editor.can_redo());
    assert_eq!(
        Project::from_json(&after, None).unwrap(),
        *editor.root_project()
    );
}
