use ct_model::annotation::MAX_FREEHAND_POINTS;
use ct_model::cursor::{CursorRecord, CursorWriter};
use ct_model::recording_drawing::{
    Drawing, DrawingEvent, DrawingTool, RecordedPoint, RecordingDrawings,
};
use ct_model::{Annotation, Clip, ClipSource, Project, Time};
fn t(s: f64) -> Time {
    Time::from_seconds(s)
}
fn pen() -> Drawing {
    Drawing {
        tool: DrawingTool::Pen,
        from: [20.0, 30.0],
        to: [20.0, 30.0],
        color: [255, 0, 0, 255],
        width: 8.0,
        amount: 0.0,
        points: vec![
            RecordedPoint {
                position: [20.0, 30.0],
                elapsed: t(0.0),
            },
            RecordedPoint {
                position: [120.0, 30.0],
                elapsed: t(0.5),
            },
            RecordedPoint {
                position: [120.0, 130.0],
                elapsed: t(1.0),
            },
            RecordedPoint {
                position: [20.0, 130.0],
                elapsed: t(1.5),
            },
            RecordedPoint {
                position: [20.0, 30.0],
                elapsed: t(2.0),
            },
        ],
    }
}
#[test]
fn closed_freehand_path_keeps_all_vertices_and_recorded_tempo() {
    let d = pen();
    assert!(d.valid([640, 360]));
    let (a, center, angle) = d.annotation();
    assert_eq!(center, [70.0, 80.0]);
    assert_eq!(angle, 0.0);
    let path = a.freehand.as_ref().unwrap();
    assert_eq!(path.points.len(), 5);
    for (p, original) in path.points.iter().zip(&d.points) {
        let restored = [
            center[0] - a.size[0] * 0.5 + p[0] * a.size[0],
            center[1] - a.size[1] * 0.5 + p[1] * a.size[1],
        ];
        assert!(
            (restored[0] - original.position[0]).abs() < 0.001
                && (restored[1] - original.position[1]).abs() < 0.001
        );
    }
    let sketch = a.sketch.as_ref().unwrap();
    assert_eq!(sketch.at(t(0.5)), 0.25);
    assert_eq!(sketch.at(t(1.5)), 0.75);
    assert_eq!(sketch.at(t(2.0)), 1.0);
    let mut bytes = Vec::new();
    let mut writer = CursorWriter::new(&mut bytes, 640, 360).unwrap();
    writer
        .write(&CursorRecord::Drawing {
            t: t(3.0),
            event: DrawingEvent::Add {
                id: 1,
                drawing: d.clone(),
            },
        })
        .unwrap();
    writer
        .write(&CursorRecord::Drawing {
            t: t(4.0),
            event: DrawingEvent::Clear,
        })
        .unwrap();
    writer.flush().unwrap();
    let log = RecordingDrawings::read(bytes.as_slice()).unwrap();
    assert_eq!(log.items[0].start, t(1.0));
    assert_eq!(log.items[0].end, Some(t(4.0)));
    assert_eq!(log.items[0].drawing, d);
}
#[test]
fn pen_dots_and_axis_aligned_paths_are_valid_but_invalid_points_and_times_are_rejected() {
    let mut d = pen();
    d.points.truncate(1);
    d.to = d.from;
    assert!(d.valid([640, 360]));
    assert!(d.annotation().0.sketch.is_none());
    d.points = vec![
        RecordedPoint {
            position: d.from,
            elapsed: t(0.0),
        },
        RecordedPoint {
            position: [20.0, 80.0],
            elapsed: t(1.0),
        },
    ];
    d.to = [20.0, 80.0];
    assert!(d.valid([640, 360]));
    d.points[1].position[0] = f32::NAN;
    assert!(!d.valid([640, 360]));
    d = pen();
    d.points[2].elapsed = t(-1.0);
    assert!(!d.valid([640, 360]));
    d = pen();
    d.points[2].elapsed = t(0.25);
    assert!(!d.valid([640, 360]));
    d = pen();
    d.points = vec![d.points[0]; MAX_FREEHAND_POINTS + 1];
    assert!(!d.valid([640, 360]));
}
#[test]
fn freehand_projects_require_version_sixteen_and_preserve_paths_without_animation() {
    let mut p = Project::default();
    assert_eq!(p.required_version(), 1);
    let mut a = pen().annotation().0;
    let path = a.freehand.clone();
    a.sketch = None;
    let id = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                t(4.0),
                ClipSource::Annotation(Box::new(a)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    assert_eq!(p.required_version(), 16);
    let group = p.timeline.group_clips(&[id]).unwrap();
    assert_eq!(
        p.required_version(),
        16,
        "nested paths also require the new reader"
    );
    let json = p.to_json(None).unwrap();
    assert!(json.contains("\"version\": 16"));
    let loaded = Project::from_json(&json, None).unwrap();
    let nested = loaded.timeline.at_path(&[group]).unwrap();
    let ClipSource::Annotation(a) = &nested.tracks[0].clips[0].source else {
        panic!()
    };
    assert_eq!(a.freehand, path);
    assert!(a.sketch.is_none());
}
#[test]
fn malformed_freehand_geometry_cannot_be_saved_or_loaded_as_a_valid_project() {
    let mut p = Project::default();
    let a = Annotation::freehand(vec![[0.0, 0.0]], [100.0, 100.0], [255; 4], 8.0);
    let clip = Clip::new(
        Time::ZERO,
        t(2.0),
        ClipSource::Annotation(Box::new(a)),
        Time::ZERO,
        None,
    );
    let id = p.timeline.insert_clip(0, clip).unwrap();
    let valid_json = p.to_json(None).unwrap();
    Project::from_json(&valid_json, None).unwrap();
    let location = p.timeline.find(id).unwrap();
    let ClipSource::Annotation(a) =
        &mut p.timeline.tracks[location.track].clips[location.index].source
    else {
        panic!()
    };
    a.freehand.as_mut().unwrap().points[0][0] = 1.1;
    assert!(
        p.to_json(None)
            .unwrap_err()
            .to_string()
            .contains("invalid freehand stroke")
    );
    let json = serde_json::to_string(&p).unwrap();
    assert!(
        Project::from_json(&json, None)
            .unwrap_err()
            .to_string()
            .contains("invalid freehand stroke")
    );
}
