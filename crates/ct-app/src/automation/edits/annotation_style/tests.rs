//! Existing Shape+TextBlock metadata only; no font/render/source I/O.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Annotation, Clip, Group, Project, Time,
    annotation::{HAlign, LineEnd, Shadow, ShapeKind, Stroke},
    effects::Border,
};
use egui::Context;

fn fixture() -> (Timeline, ClipId) {
    let mut annotation = Annotation::text("Retained literal text\nsecond line");
    annotation.size = [610.0, 240.0];
    annotation.style.fill = Some([20, 30, 40, 99]);
    annotation.style.corner_radius = 17.0;
    annotation.style.shadow = Some(Shadow::default());
    let text = annotation.text.as_mut().unwrap();
    text.outline = Some(Stroke {
        color: [10, 20, 30, 150],
        width: 3.0,
        dashed: true,
    });
    text.padding = -0.0;
    text.line_height = 1.75;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Annotation(Box::new(annotation)),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained label".into());
    clip.effects.border = Some(Border::default());
    clip.transform
        .position
        .set_at(Time::from_millis(77), [4.0, 8.0], true);
    clip.audio.volume.set_at(Time::from_millis(90), 0.5, true);
    let mut timeline = Timeline::with_tracks(2);
    let first = timeline.insert_clip(0, clip.clone()).unwrap();
    timeline.insert_clip(1, clip).unwrap();
    timeline.captions.add(
        Time::ZERO,
        Time::from_millis(1000),
        "Retained caption".into(),
    );
    timeline.add_marker(Time::from_millis(500), "Retained marker");
    (timeline, first)
}
fn values() -> Parameters<'static> {
    Parameters {
        font: "Literal unavailable family",
        size_millipixels: 32_125,
        color: [70, 140, 210, 90],
        bold: true,
        italic: true,
        align: CaptionAlignment::Right,
        valign: AnnotationVAlign::Bottom,
    }
}
fn expected_text(timeline: &mut Timeline) -> &mut TextBlock {
    let ClipSource::Annotation(annotation) = &mut timeline.tracks[0].clips[0].source else {
        panic!("annotation fixture");
    };
    annotation.text.as_mut().unwrap()
}

#[test]
fn annotation_style_only_changes_seven_fields_and_retains_true_noop_and_source_guards() {
    let (original, id) = fixture();
    let mut actual = original.clone();
    let mut expected = original.clone();
    let text = expected_text(&mut expected);
    text.font = "Literal unavailable family".into();
    text.size = 32.125;
    text.color = [70, 140, 210, 90];
    text.bold = true;
    text.italic = true;
    text.align = HAlign::Right;
    text.valign = VAlign::Bottom;
    set(&mut actual, id, values()).unwrap();
    assert_eq!(actual, expected);
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(&mut actual, id, values()).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    assert_eq!(
        expected_text(&mut actual).padding.to_bits(),
        (-0.0_f32).to_bits()
    );
    for (font, size) in [("", 6_000), ("A", 600_000)] {
        let mut value = values();
        value.font = font;
        value.size_millipixels = size;
        set(&mut actual, id, value).unwrap();
        assert_eq!(expected_text(&mut actual).font, font);
        assert_eq!(expected_text(&mut actual).size, size as f32 / 1000.0);
    }
    for (font, size) in [
        ("Family\ncontrol", 32_000),
        ("Family", 5_999),
        ("Family", 600_001),
    ] {
        let mut actual = original.clone();
        let mut value = values();
        value.font = font;
        value.size_millipixels = size;
        assert!(set(&mut actual, id, value).is_err());
        assert_eq!(actual, original);
    }
    let too_long = "界".repeat(86);
    let mut value = values();
    value.font = &too_long;
    let mut actual = original.clone();
    assert!(set(&mut actual, id, value).is_err());
    assert_eq!(actual, original);
    for reason in 0..6 {
        let mut actual = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => actual.tracks[1].clips[0].id = id,
            2 => actual.tracks[0].locked = true,
            3 => actual.tracks[0].clips[0].source = ClipSource::Color([255; 4]),
            4 => {
                actual.tracks[0].clips[0].source = ClipSource::Annotation(Box::new(
                    Annotation::shape(ShapeKind::Rectangle, [255; 4]),
                ))
            }
            5 => {
                let ClipSource::Annotation(a) = &mut actual.tracks[0].clips[0].source else {
                    unreachable!()
                };
                a.kind = ct_model::annotation::AnnotationKind::Line {
                    start: LineEnd::None,
                    end: LineEnd::Arrow,
                };
            }
            _ => {}
        }
        let before = actual.clone();
        assert!(set(&mut actual, target, values()).is_err());
        assert_eq!(actual, before, "guard{reason}");
    }
}
fn op(id: ClipId) -> Edit {
    Edit::SetAnnotationTextStyle {
        clip: U64(id.0),
        font: values().font.into(),
        size_millipixels: U64(32_125),
        color: [70, 140, 210, 90],
        bold: true,
        italic: true,
        align: CaptionAlignment::Right,
        valign: AnnotationVAlign::Bottom,
    }
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}
#[test]
fn annotation_style_focused_actor_retains_atomic_one_undo_noop_and_fixedpoint_guard() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (child, id) = fixture();
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    assert!(app.doc.editor.focus(vec![group]));
    app.state.selection = vec![id];
    app.state.playhead = Time(7);
    app.state.timeline.range = Some((Time(1), Time(8)));
    let original = app.root_project().clone();
    let before = history(&app);
    let view = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let result = edits::apply(&mut app, &[op(id)], "Generated annotation style").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::SetAnnotationTextStyle { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    set(
        expected.timeline.at_path_mut(&[group]).unwrap(),
        id,
        values(),
    )
    .unwrap();
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal annotation style")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let mut missing = op(id);
    if let Edit::SetAnnotationTextStyle { clip, .. } = &mut missing {
        *clip = U64(u64::MAX)
    }
    let mut first = op(id);
    if let Edit::SetAnnotationTextStyle { bold, .. } = &mut first {
        *bold = false
    }
    let failed = edits::apply(
        &mut app,
        &[first, missing],
        "Atomic refused annotation style",
    )
    .err()
    .unwrap();
    assert_eq!((failed.code, failed.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &changed);
    assert_eq!(history(&app), changed_history);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), before.1);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &changed);
    app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        let wrapper = &mut p.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let stale = app.root_project().clone();
    let stale_history = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[op(id)], "Refuse stale wrapper")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale);
    assert_eq!(history(&app), stale_history);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        view
    );
}
