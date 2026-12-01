use super::*;
use crate::{EditorApp, settings::Settings};
use ct_model::{
    Clip, ClipSource, Time, Timeline,
    svg::{SvgArtwork, SvgFill, SvgGradientStop, SvgLinearGradient, SvgPaint, SvgShape},
};
use std::sync::Arc;

#[test]
fn svg_gradient_pages_read137_literal_legacy_stops_in_order_without_float_or_geometry_validation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let artwork = Arc::new(SvgArtwork {
        name: "Private name".into(),
        viewport: [0, 0],
        shapes: vec![SvgShape {
            path: Vec::new(),
            transform: [f64::INFINITY; 6],
            fill: Some(SvgFill {
                paint: SvgPaint {
                    original: [255; 4],
                    override_color: Some([1; 4]),
                    opacity: f32::NAN,
                    gradient: Some(0),
                },
                even_odd: false,
            }),
            stroke: None,
        }],
        clip_rects: Vec::new(),
        opacity_groups: Vec::new(),
        gradients: vec![
            SvgLinearGradient {
                start: [f64::NAN; 2],
                end: [f64::INFINITY; 2],
                spread: Default::default(),
                stops: (0_usize..137)
                    .map(|index| SvgGradientStop {
                        offset: f64::from_bits(0x7ff8000000000029),
                        original: [index as u8, 2, 3, index as u8],
                        override_color: (index.is_multiple_of(2)).then_some([4, 5, 6, 7]),
                        opacity: Some(f64::NEG_INFINITY),
                    })
                    .collect(),
            }
            .into(),
            SvgLinearGradient {
                start: [0.0; 2],
                end: [0.0; 2],
                spread: Default::default(),
                stops: Vec::new(),
            }
            .into(),
        ],
    });
    let mut id = None;
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline = Timeline::with_tracks(2);
        id = Some(
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Color([1; 4]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Svg(artwork.clone());
        clip.start = Time(-13);
        clip.duration = Time(-7);
        clip.source_in = Time(-99);
        project.timeline.tracks[0].locked = true;
    });
    let id = U64(id.unwrap().0);
    let session = Session::new(&app, "owned-gradient-page-fixture".into()).unwrap();
    let before = format!("{:?}", app.root_project());
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
        app.doc.editor.identity_epoch(),
    );
    let mut all = Vec::new();
    for (offset, count, next) in [
        (0, 64, Some(U64(64))),
        (64, 64, Some(U64(128))),
        (128, 9, None),
    ] {
        let Outcome::SvgGradientStopsInfo { inspection } = session
            .inspect_svg_gradient_stops(&app, id, U64(0), false, offset, 64)
            .unwrap()
        else {
            panic!("raw gradient page")
        };
        assert_eq!(inspection.document, session.document_ref(&app));
        assert_eq!(inspection.clip, id);
        assert_eq!(inspection.shape_index, U64(0));
        assert!(!inspection.stroke);
        assert_eq!(inspection.total_count, U64(137));
        assert_eq!(inspection.stops.len(), count);
        assert_eq!(inspection.next_offset, next);
        all.extend(inspection.stops);
    }
    assert_eq!(all.len(), 137);
    for (index, stop) in all.iter().enumerate() {
        assert_eq!(stop.stop_index, U64(index as u64));
        assert_eq!(stop.original, [index as u8, 2, 3, index as u8]);
        assert_eq!(
            stop.override_color,
            (index.is_multiple_of(2)).then_some([4, 5, 6, 7])
        );
    }
    for offset in [137, u64::MAX] {
        let Outcome::SvgGradientStopsInfo { inspection } = session
            .inspect_svg_gradient_stops(&app, id, U64(0), false, offset, 64)
            .unwrap()
        else {
            unreachable!()
        };
        assert!(inspection.stops.is_empty() && inspection.next_offset.is_none());
        assert_eq!(inspection.total_count, U64(137));
    }
    for (shape, stroke) in [(0, true), (1, false), (u64::MAX, false)] {
        assert_eq!(
            session
                .inspect_svg_gradient_stops(&app, id, U64(shape), stroke, 0, 64)
                .unwrap_err()
                .code,
            Code::NotFound
        );
    }
    for limit in [0, 65] {
        assert_eq!(
            session
                .inspect_svg_gradient_stops(&app, id, U64(0), false, 0, limit)
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    assert_eq!(
        session
            .inspect_svg_gradient_stops(&app, U64(0), U64(0), false, 0, 64)
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert_eq!(
        session
            .inspect_svg_gradient_stops(&app, U64(u64::MAX), U64(0), false, 0, 64)
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty(),
            app.doc.editor.identity_epoch()
        ),
        history
    );
    assert_eq!(
        artwork.gradients[0].stops()[0].offset.to_bits(),
        0x7ff8000000000029
    );
    app.doc.editor.apply_root_untracked(|project| {
        let ClipSource::Svg(artwork) = &mut project.timeline.tracks[0].clips[0].source else {
            unreachable!()
        };
        Arc::make_mut(artwork).shapes[0]
            .fill
            .as_mut()
            .unwrap()
            .paint
            .gradient = Some(1);
    });
    let Outcome::SvgGradientStopsInfo { inspection } = session
        .inspect_svg_gradient_stops(&app, id, U64(0), false, u64::MAX, 64)
        .unwrap()
    else {
        unreachable!()
    };
    assert_eq!(inspection.total_count, U64(0));
    assert!(inspection.stops.is_empty() && inspection.next_offset.is_none());
    app.doc.editor.apply_root_untracked(|project| {
        let duplicate = project.timeline.tracks[0].clips[0].clone();
        project.timeline.tracks[1].clips.push(duplicate);
    });
    assert_eq!(
        session
            .inspect_svg_gradient_stops(&app, id, U64(0), false, 0, 64)
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
}
