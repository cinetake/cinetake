use super::*;
use crate::{EditorApp, settings::Settings};
use ct_model::{
    Clip, ClipSource, FrameRate, Time, Timeline,
    lottie::{LottieArtwork, LottieLayer, LottiePaintTrack, LottieTrack, LottieTransform},
    svg::{SvgArtwork, SvgCap, SvgFill, SvgJoin, SvgPaint, SvgShape, SvgStroke},
};
use serde_json::json;
use std::sync::Arc;

fn shape(index: usize) -> SvgShape {
    let paint = SvgPaint {
        original: [index as u8, 2, 3, 4],
        override_color: index.is_multiple_of(3).then_some([9, 8, 7, 6]),
        opacity: f32::NAN,
        gradient: (index % 3 == 1).then_some(usize::MAX),
    };
    SvgShape {
        path: Vec::new(),
        transform: [f64::INFINITY; 6],
        fill: (!index.is_multiple_of(4)).then_some(SvgFill {
            paint,
            even_odd: false,
        }),
        stroke: index.is_multiple_of(2).then_some(SvgStroke {
            paint,
            width: -5.0,
            cap: SvgCap::Butt,
            join: SvgJoin::Miter,
            miter_limit: -1.0,
            dash: None,
        }),
    }
}

#[test]
fn artwork_shape_pages_read_literal_svg_and_lottie_defaults_and_empty_legacy_layers_without_validation()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let svg = Arc::new(SvgArtwork {
        name: "Private name not returned".into(),
        viewport: [0, 0],
        shapes: (0..137).map(shape).collect(),
        clip_rects: Vec::new(),
        opacity_groups: Vec::new(),
        gradients: Vec::new(),
    });
    let layer = |shapes| LottieLayer {
        in_frame: -99.0,
        out_frame: -101.0,
        transform: LottieTransform::default(),
        opacity: LottieTrack::Static(500.0),
        shapes,
        paint_tracks: vec![LottiePaintTrack {
            shape: usize::MAX,
            stroke: true,
            color: LottieTrack::Static([0.0, 1.0, 0.0]),
        }],
        paint_opacity_tracks: Vec::new(),
        opacity_groups: Vec::new(),
        transform_groups: Vec::new(),
    };
    let lottie = Arc::new(LottieArtwork {
        name: "Not returned".into(),
        viewport: [0, 0],
        frame_rate: FrameRate::FPS_30,
        in_frame: 9,
        out_frame: -9,
        layers: vec![layer(Vec::new()), layer((0..137).map(shape).collect())],
    });
    let mut ids = Vec::new();
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline = Timeline::with_tracks(3);
        for track in 0..3 {
            ids.push(
                project
                    .timeline
                    .insert_clip(
                        track,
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
        }
        project.timeline.tracks[0].clips[0].source = ClipSource::Svg(svg.clone());
        project.timeline.tracks[1].clips[0].source = ClipSource::Lottie(lottie.clone());
        for track in &mut project.timeline.tracks {
            track.locked = true;
            track.clips[0].start = Time(-13);
            track.clips[0].duration = Time(-7);
            track.clips[0].source_in = Time(-99);
        }
    });
    let session = Session::new(&app, "owned-artwork-shapes-fixture".into()).unwrap();
    let before = format!("{:?}", app.root_project());
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
        app.doc.editor.identity_epoch(),
    );
    for (id, layer_index, layer_count) in [(ids[0], 0, 1), (ids[1], 1, 2)] {
        let mut all = Vec::new();
        for (offset, count, next) in [
            (0, 64, Some(U64(64))),
            (64, 64, Some(U64(128))),
            (128, 9, None),
        ] {
            let Outcome::ArtworkShapesInfo { inspection } = session
                .inspect_artwork_shapes(&app, U64(id.0), U64(layer_index), offset, 64)
                .unwrap()
            else {
                panic!("raw paints")
            };
            assert_eq!(inspection.document, session.document_ref(&app));
            assert_eq!(inspection.clip, U64(id.0));
            assert_eq!(inspection.layer_index, U64(layer_index));
            assert_eq!(inspection.layer_count, U64(layer_count));
            assert_eq!(inspection.shape_count, U64(137));
            assert_eq!(inspection.shapes.len(), count);
            assert_eq!(inspection.next_offset, next);
            all.extend(inspection.shapes);
        }
        for (index, row) in all.iter().enumerate() {
            assert_eq!(row.shape_index, U64(index as u64));
            assert_eq!(row.fill.is_some(), index % 4 != 0);
            assert_eq!(row.stroke.is_some(), index % 2 == 0);
            for paint in [&row.fill, &row.stroke].into_iter().flatten() {
                assert_eq!(paint.original, [index as u8, 2, 3, 4]);
                assert_eq!(
                    paint.override_color,
                    index.is_multiple_of(3).then_some([9, 8, 7, 6])
                );
                assert_eq!(
                    paint.has_gradient,
                    index % 3 == 1,
                    "literal dangling index, without a gradient-table lookup"
                );
            }
        }
        assert_eq!(
            serde_json::to_value(&all[0]).unwrap(),
            json!({"shape_index":"0","fill":null,"stroke":{"original":[0,2,3,4],"override_color":[9,8,7,6],"has_gradient":false}})
        );
        for offset in [137, u64::MAX] {
            let Outcome::ArtworkShapesInfo { inspection } = session
                .inspect_artwork_shapes(&app, U64(id.0), U64(layer_index), offset, 64)
                .unwrap()
            else {
                unreachable!()
            };
            assert!(inspection.shapes.is_empty() && inspection.next_offset.is_none());
            assert_eq!(inspection.shape_count, U64(137));
        }
    }
    for offset in [0, u64::MAX] {
        let Outcome::ArtworkShapesInfo { inspection } = session
            .inspect_artwork_shapes(&app, U64(ids[1].0), U64(0), offset, 64)
            .unwrap()
        else {
            unreachable!()
        };
        assert!(inspection.shapes.is_empty() && inspection.next_offset.is_none());
        assert_eq!(inspection.shape_count, U64(0));
        assert_eq!(inspection.layer_count, U64(2));
    }
    for (id, layer) in [
        (ids[0], 1),
        (ids[0], u64::MAX),
        (ids[1], 2),
        (ids[1], u64::MAX),
        (ids[2], 0),
    ] {
        assert_eq!(
            session
                .inspect_artwork_shapes(&app, U64(id.0), U64(layer), 0, 64)
                .unwrap_err()
                .code,
            Code::NotFound
        );
    }
    assert_eq!(
        session
            .inspect_artwork_shapes(&app, U64(u64::MAX), U64(0), 0, 64)
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert_eq!(
        session
            .inspect_artwork_shapes(&app, U64(0), U64(0), 0, 64)
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    for limit in [0, 65] {
        assert_eq!(
            session
                .inspect_artwork_shapes(&app, U64(ids[0].0), U64(0), 0, limit)
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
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
    assert!(Arc::ptr_eq(
        match &app.project().timeline.tracks[0].clips[0].source {
            ClipSource::Svg(value) => value,
            _ => unreachable!(),
        },
        &svg
    ));
    assert!(Arc::ptr_eq(
        match &app.project().timeline.tracks[1].clips[0].source {
            ClipSource::Lottie(value) => value,
            _ => unreachable!(),
        },
        &lottie
    ));
    app.doc.editor.apply_root_untracked(|project| {
        let duplicate = project.timeline.tracks[0].clips[0].clone();
        project.timeline.tracks[2].clips.push(duplicate);
    });
    assert_eq!(
        session
            .inspect_artwork_shapes(&app, U64(ids[0].0), U64(0), 0, 64)
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
}
