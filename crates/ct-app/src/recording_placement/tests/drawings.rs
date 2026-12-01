use super::*;
use crate::recording_drawings::attach;
use ct_model::annotation::{AnnotationKind, EffectKind};
use ct_model::recording_drawing::{Drawing, DrawingTool, RecordingDrawings, TimedDrawing};

fn drawings() -> RecordingDrawings {
    RecordingDrawings {
        size: [640, 480],
        items: vec![
            TimedDrawing {
                start: s(0.5),
                end: Some(s(2.0)),
                drawing: Drawing {
                    points: Vec::new(),
                    tool: DrawingTool::Rectangle,
                    from: [30.0, 50.0],
                    to: [200.0, 180.0],
                    color: [255, 0, 0, 255],
                    width: 5.0,
                    amount: 0.5,
                },
            },
            TimedDrawing {
                start: s(1.0),
                end: None,
                drawing: Drawing {
                    points: Vec::new(),
                    tool: DrawingTool::Pixelate,
                    from: [240.0, 120.0],
                    to: [400.0, 220.0],
                    color: [255; 4],
                    width: 5.0,
                    amount: 32.0,
                },
            },
        ],
    }
}
fn child(project: &Project, screen: ClipId) -> &ct_model::Group {
    let ClipSource::Group(group) = &project.timeline.clip(screen).unwrap().source else {
        panic!("editable group expected")
    };
    group
}
#[test]
fn recorded_drawings_import_as_independent_clips_in_one_undo_step() {
    let (before, labels, markers) = fixture();
    let mut editor = Editor::new(before.clone());
    let placed = editor
        .apply("Add recording", |project| {
            let placed = place(project, MediaId(1), Some(MediaId(2)), &markers, &labels)?;
            attach(project, placed.screen, &drawings(), "Live drawings")?;
            Ok::<_, EditError>(placed)
        })
        .unwrap();
    let group = child(editor.project(), placed.screen);
    assert_eq!(group.canvas, Some([640, 480]));
    assert_eq!(group.timeline.tracks.len(), 3);
    assert_eq!(
        group.timeline.tracks[0].clips[0].source.media_id(),
        Some(MediaId(1))
    );
    assert_eq!(
        (
            group.timeline.tracks[1].clips[0].start,
            group.timeline.tracks[1].clips[0].duration
        ),
        (s(0.5), s(1.5))
    );
    let mask = &group.timeline.tracks[2].clips[0];
    assert_eq!((mask.start, mask.duration), (s(1.0), s(3.0)));
    assert_eq!(mask.transform.position.value, [0.0, -70.0]);
    let ClipSource::Annotation(annotation) = &mask.source else {
        panic!("editable annotation expected")
    };
    assert!(
        matches!(annotation.kind, AnnotationKind::Effect(effect) if effect.kind==EffectKind::Pixelate && effect.amount==32.0)
    );
    assert_eq!(
        editor.project().media,
        before.media,
        "original media and input log references are unchanged"
    );
    let saved = editor.project().to_json(None).unwrap();
    let loaded = Project::from_json(&saved, None).unwrap();
    assert_eq!(&loaded, editor.project());
    editor.undo();
    assert_eq!(
        editor.project(),
        &before,
        "one undo removes the whole recording and its drawings"
    );
    editor.redo();
    assert_eq!(editor.project(), &loaded);
}
#[test]
fn layout_and_cuts_preserve_the_source_coordinates_and_time_of_drawings() {
    let (mut project, labels, markers) = fixture();
    let placed = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    attach(&mut project, placed.screen, &drawings(), "Drawings").unwrap();
    let inner = child(&project, placed.screen).clone();
    let mut options = crate::quick_layout::LayoutOptions::from_project(&project);
    options.aspect = crate::quick_layout::Aspect::Portrait;
    options.padding = 0.1;
    crate::quick_layout::apply(&mut project, placed.screen, placed.camera, &options).unwrap();
    assert_eq!(child(&project, placed.screen), &inner);
    assert_eq!(project.settings.canvas, [1080, 1920]);
    let cut = placed.start + s(1.5);
    let rights = project.timeline.split(&[placed.screen], cut).unwrap();
    let right = rights
        .iter()
        .find_map(|id| {
            project
                .timeline
                .clip(*id)
                .filter(|c| matches!(c.source, ClipSource::Group(_)))
        })
        .unwrap();
    assert_eq!(right.source_in, s(1.5));
    let ClipSource::Group(group) = &right.source else {
        unreachable!()
    };
    assert_eq!(
        **group, inner,
        "cut keeps the original source timeline inside the right-hand group"
    );
    assert_eq!(
        project.timeline.clip(placed.screen).unwrap().duration,
        s(1.5)
    );
    project.timeline.validate().unwrap();
}
#[test]
fn interrupted_takes_clip_lifetimes_and_ignore_drawings_after_the_available_picture() {
    let (mut project, labels, markers) = fixture();
    let placed = place(&mut project, MediaId(1), None, &markers, &labels).unwrap();
    let mut log = drawings();
    log.items.push(TimedDrawing {
        start: s(20.0),
        end: None,
        drawing: log.items[0].drawing.clone(),
    });
    log.items[0].end = Some(s(50.0));
    attach(&mut project, placed.screen, &log, "Drawings").unwrap();
    let group = child(&project, placed.screen);
    assert_eq!(group.timeline.tracks.len(), 3);
    assert_eq!(group.timeline.tracks[1].clips[0].end(), s(4.0));
    assert_eq!(group.timeline.tracks[2].clips[0].end(), s(4.0));
}
#[test]
fn mismatched_logs_cannot_put_a_mask_over_the_wrong_recorded_pixels() {
    let (mut project, labels, markers) = fixture();
    let placed = place(&mut project, MediaId(1), None, &markers, &labels).unwrap();
    let before = project.clone();
    let mut log = drawings();
    log.size = [1920, 1080];
    assert!(attach(&mut project, placed.screen, &log, "Drawings").is_err());
    assert_eq!(project, before);
}
