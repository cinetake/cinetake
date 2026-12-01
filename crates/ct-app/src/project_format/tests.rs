use super::*;
use crate::export_presets::{ExportOptions, build_job};
use crate::scoped_editor::ScopedEditor;
use ct_model::{Clip, ClipSource, Group, Time, Timeline};

#[test]
fn presets_cover_each_aspect_and_resolution_without_invalid_formats() {
    for preset in CanvasPreset::ALL {
        let mut draft = FormatDraft::from_project(&Project::default());
        draft.canvas = preset.canvas();
        assert_eq!(CanvasPreset::for_canvas(draft.canvas), Some(preset));
        for rate in FrameRate::PRESETS {
            draft.frame_rate = rate;
            assert_eq!(draft.validate(), Ok(()));
        }
    }
    assert_eq!(CanvasPreset::for_canvas([1234, 678]), None);
}

#[test]
fn invalid_dimensions_and_rates_are_rejected_without_mutation() {
    let mut project = Project::default();
    let original = project.clone();
    for canvas in [[0, 1080], [1, 1], [8193, 720], [8192, 8192]] {
        let draft = FormatDraft {
            canvas,
            ..FormatDraft::from_project(&project)
        };
        assert_eq!(draft.validate(), Err(FormatError::Canvas));
        assert!(draft.apply(&mut project).is_err());
        assert_eq!(project, original);
    }
    for frame_rate in [
        FrameRate { num: 0, den: 1 },
        FrameRate { num: 30, den: 0 },
        FrameRate::new(1, 2),
        FrameRate::new(241, 1),
        FrameRate::new(u32::MAX, u32::MAX),
    ] {
        let draft = FormatDraft {
            frame_rate,
            ..FormatDraft::from_project(&project)
        };
        assert_eq!(draft.validate(), Err(FormatError::FrameRate));
        assert!(draft.apply(&mut project).is_err());
        assert_eq!(project, original);
    }
    for canvas in [[2, 2], [7680, 4320], [8192, 4096]] {
        assert!(
            FormatDraft {
                canvas,
                ..FormatDraft::from_project(&project)
            }
            .validate()
            .is_ok()
        );
    }
}

#[test]
fn draft_cancel_and_unchanged_apply_do_not_create_history() {
    let project = Project::default();
    let mut editor = ScopedEditor::new(project.clone());
    let mut draft = FormatDraft::from_project(&project);
    draft.canvas = [1080, 1920];
    draft.frame_rate = FrameRate::FPS_59_94;
    assert_ne!(draft, FormatDraft::from_project(&project));
    assert_eq!(editor.root_project(), &project);
    assert!(!editor.is_dirty() && !editor.can_undo());
    let unchanged = FormatDraft::from_project(&project);
    editor
        .apply_root_edit("Project format", |p| unchanged.apply(p))
        .unwrap();
    assert!(!editor.is_dirty() && !editor.can_undo());
}

#[test]
fn root_format_is_one_undo_and_preserves_group_canvases_and_timeline_times() {
    for group_canvas in [None, Some([640, 360])] {
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::from_seconds(0.017),
                    Time::from_seconds(2.113),
                    ClipSource::Color([150, 50, 20, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let mut project = Project::default();
        let id = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_seconds(1.1),
                    Time::from_seconds(2.13),
                    ClipSource::Group(Box::new(Group {
                        timeline: child,
                        canvas: group_canvas,
                    })),
                    Time::ZERO,
                    Some(Time::from_seconds(2.13)),
                ),
            )
            .unwrap();
        let mut editor = ScopedEditor::new(project.clone());
        assert!(editor.focus(vec![id]));
        let draft = FormatDraft {
            canvas: [1080, 1920],
            frame_rate: FrameRate::FPS_59_94,
        };
        editor
            .apply_root_edit("Project format", |p| draft.apply(p))
            .unwrap();
        assert_eq!(editor.root_project().settings.canvas, draft.canvas);
        assert_eq!(editor.root_project().settings.frame_rate, draft.frame_rate);
        assert_eq!(editor.root_project().timeline, project.timeline);
        assert_eq!(
            editor.project().settings.canvas,
            group_canvas.unwrap_or(draft.canvas)
        );
        assert_eq!(editor.project().settings.frame_rate, draft.frame_rate);
        assert_eq!(editor.path(), [id]);
        assert!(editor.is_dirty());
        let changed = editor.root_project().clone();
        assert!(editor.undo());
        assert_eq!(editor.root_project(), &project);
        assert!(!editor.can_undo());
        assert!(editor.redo());
        assert_eq!(editor.root_project(), &changed);
    }
}

#[test]
fn custom_rational_rate_persists_without_version_change_and_drives_default_export() {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([0, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let version = project.required_version();
    let draft = FormatDraft {
        canvas: [1234, 678],
        frame_rate: FrameRate::new(48_000, 1001),
    };
    draft.apply(&mut project).unwrap();
    assert_eq!(project.required_version(), version);
    let loaded = Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
    assert_eq!(loaded, project);
    let options = ExportOptions {
        hardware: false,
        ..Default::default()
    };
    let job = build_job(&loaded, &options, "custom-format.mp4".into()).unwrap();
    assert_eq!(job.size, draft.canvas);
    assert_eq!(job.frame_rate, draft.frame_rate);
}
