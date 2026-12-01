use ct_model::project_theme::{ProjectTheme, ThemePreset};
use ct_model::{Annotation, Clip, ClipSource, Editor, Project, Time};

fn fixture() -> Project {
    let mut project = Project::default();
    let mut annotation = Annotation::text("Keep this text");
    annotation.style.shadow = Some(Default::default());
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.group_clips(&[id]).unwrap();
    project
}

#[test]
fn applying_a_theme_changes_only_present_colors_and_font_recursively() {
    let mut project = fixture();
    let before = project.clone();
    let theme = ThemePreset::Paper.theme();
    assert_eq!(project.apply_theme(theme.clone()).unwrap(), 1);
    assert_eq!(project.theme, Some(theme.clone()));
    let mut expected = before;
    expected.theme = Some(theme.clone());
    expected.timeline.for_each_clip_mut(|clip| {
        if let ClipSource::Annotation(annotation) = &mut clip.source {
            annotation.style.fill = annotation.style.fill.map(|_| theme.palette.fill);
            annotation.style.shadow.as_mut().unwrap().color = theme.palette.shadow;
            let text = annotation.text.as_mut().unwrap();
            text.font = theme.font.clone();
            text.color = theme.palette.text;
        }
    });
    assert_eq!(
        project, expected,
        "text, timing, geometry, IDs, effects and keyframes stay intact"
    );
    assert_eq!(
        project.apply_theme(theme).unwrap(),
        0,
        "reapplying is idempotent"
    );
}

#[test]
fn unused_theme_is_omitted_and_only_use_requires_version_five() {
    let project = Project::default();
    assert_eq!(project.required_version(), 1);
    assert!(!project.to_json(None).unwrap().contains("\"theme\""));
    let mut themed = fixture();
    assert_eq!(themed.required_version(), 4);
    themed.apply_theme(ThemePreset::Studio.theme()).unwrap();
    assert_eq!(themed.required_version(), 5);
    assert_eq!(
        Project::from_json(&themed.to_json(None).unwrap(), None).unwrap(),
        themed
    );
    themed.theme = None;
    assert_eq!(themed.required_version(), 4);
}

#[test]
fn theme_application_is_one_undo_step_and_future_annotations_use_the_default() {
    let project = fixture();
    let mut editor = Editor::new(project.clone());
    let theme = ThemePreset::Ember.theme();
    editor
        .apply("Apply theme", |p| p.apply_theme(theme.clone()))
        .unwrap();
    let mut annotation = Annotation::arrow([1, 2, 3, 255]);
    let size = annotation.size;
    editor.project().theme_annotation(&mut annotation);
    assert_eq!(annotation.size, size);
    assert_eq!(annotation.style.stroke.unwrap().color, theme.palette.stroke);
    editor.undo();
    assert_eq!(editor.project(), &project);
    assert!(!editor.can_undo());
    editor.redo();
    assert_eq!(editor.project().theme, Some(theme));
}

#[test]
fn invalid_font_rejects_atomically_and_invalid_persisted_theme_is_rejected() {
    let mut project = fixture();
    let before = project.clone();
    for font in ["".into(), "\ninvalid".into(), "a".repeat(257)] {
        let theme = ProjectTheme {
            font,
            ..ThemePreset::Studio.theme()
        };
        let mut invalid = before.clone();
        invalid.theme = Some(theme.clone());
        assert!(invalid.to_json(None).is_err());
        assert!(project.apply_theme(theme).is_err());
        assert_eq!(project, before);
    }
    let mut json: serde_json::Value =
        serde_json::from_str(&project.to_json(None).unwrap()).unwrap();
    json["theme"] = serde_json::to_value(ProjectTheme {
        font: String::new(),
        ..ThemePreset::Studio.theme()
    })
    .unwrap();
    assert!(Project::from_json(&json.to_string(), None).is_err());
}

#[test]
fn palettes_keep_absent_fill_stroke_outline_and_shadow_absent() {
    for preset in ThemePreset::ALL {
        let theme = preset.theme();
        theme.validate().unwrap();
        let mut annotation = Annotation::text("Hello");
        annotation.style.fill = None;
        annotation.style.stroke = None;
        annotation.style.shadow = None;
        annotation.text.as_mut().unwrap().outline = None;
        theme.apply_to_annotation(&mut annotation);
        assert!(annotation.style.fill.is_none());
        assert!(annotation.style.stroke.is_none());
        assert!(annotation.style.shadow.is_none());
        assert!(annotation.text.as_ref().unwrap().outline.is_none());
    }
}
