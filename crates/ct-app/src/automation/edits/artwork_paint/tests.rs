//! Explicit saved slot identity, UI normalization and complete guarded no-ops.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Clip, FrameRate, Group, Project, Time,
    lottie::{
        LottieArtwork, LottieEase, LottieKey, LottieLayer, LottiePaintOpacityTrack,
        LottiePaintTrack, LottieTrack, LottieTransform,
    },
    svg::{
        SvgArtwork, SvgCap, SvgCommand, SvgFill, SvgGradientStop, SvgJoin, SvgLinearGradient,
        SvgStroke,
    },
};

fn solid(color: [u8; 4]) -> SvgPaint {
    SvgPaint {
        original: color,
        override_color: None,
        opacity: 1.0,
        gradient: None,
    }
}
fn rect() -> SvgShape {
    SvgShape {
        path: vec![
            SvgCommand::Move([-0.0, 0.0]),
            SvgCommand::Line([64.0, 0.0]),
            SvgCommand::Line([64.0, 48.0]),
            SvgCommand::Line([0.0, 48.0]),
            SvgCommand::Close,
        ],
        transform: [1.0, -0.0, 0.0, 1.0, 0.0, 0.0],
        fill: Some(SvgFill {
            paint: solid([255, 0, 0, 255]),
            even_odd: false,
        }),
        stroke: Some(SvgStroke {
            paint: solid([0, 0, 255, 255]),
            width: 4.0,
            cap: SvgCap::Butt,
            join: SvgJoin::Miter,
            miter_limit: 4.0,
            dash: None,
        }),
    }
}
fn svg() -> SvgArtwork {
    SvgArtwork {
        name: "Generated embedded SVG".into(),
        viewport: [64, 48],
        shapes: vec![rect(), rect()],
        clip_rects: vec![],
        opacity_groups: vec![],
        gradients: vec![],
    }
}
fn layer() -> LottieLayer {
    LottieLayer {
        in_frame: 0.0,
        out_frame: 60.0,
        transform: LottieTransform::default(),
        opacity: LottieTrack::Static(100.0),
        shapes: vec![rect()],
        paint_tracks: vec![LottiePaintTrack {
            shape: 0,
            stroke: false,
            color: LottieTrack::Keyframes(vec![
                LottieKey {
                    frame: 0.0,
                    value: [1.0, 0.0, 0.0],
                    easing: LottieEase::Linear,
                },
                LottieKey {
                    frame: 30.0,
                    value: [0.0, 0.0, 1.0],
                    easing: LottieEase::Hold,
                },
            ]),
        }],
        paint_opacity_tracks: vec![LottiePaintOpacityTrack {
            shape: 0,
            stroke: false,
            opacity: LottieTrack::Keyframes(vec![
                LottieKey {
                    frame: 0.0,
                    value: 100.0,
                    easing: LottieEase::Linear,
                },
                LottieKey {
                    frame: 30.0,
                    value: 50.0,
                    easing: LottieEase::Hold,
                },
            ]),
        }],
        opacity_groups: vec![],
        transform_groups: vec![],
    }
}
fn lottie() -> LottieArtwork {
    LottieArtwork {
        name: "Generated embedded animation".into(),
        viewport: [64, 48],
        frame_rate: FrameRate::FPS_30,
        in_frame: 0,
        out_frame: 60,
        layers: vec![layer(), layer()],
    }
}
fn fixture(source: ClipSource) -> (Timeline, ClipId) {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        source,
        Time::ZERO,
        Some(Time::from_millis(2000)),
    );
    clip.transform.position.set_at(Time(13), [-0.0, 23.0], true);
    clip.audio.volume.set_at(Time(17), 0.25, true);
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline.insert_clip(0, clip.clone()).unwrap();
    let other = timeline.insert_clip(1, clip).unwrap();
    timeline.link_clips(&[id, other]).unwrap();
    timeline.add_marker(Time(23), "Retained marker");
    (timeline, id)
}
fn op(id: ClipId, color: [u8; 4]) -> Edit {
    Edit::SetArtworkPaint {
        clip: U64(id.0),
        layer_index: U64(0),
        shape_index: U64(0),
        stroke: false,
        color,
    }
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool, u64) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
        app.doc.editor.identity_epoch(),
    )
}

#[test]
fn artwork_paint_exact_saved_slots_refuse_gradients_preserve_animation_and_guard_normalized_noops()
{
    if crate::isolated_ui_test::run() {
        return;
    }
    svg().validate().unwrap();
    lottie().validate().unwrap();
    for source in [
        ClipSource::Svg(Arc::new(svg())),
        ClipSource::Lottie(Arc::new(lottie())),
    ] {
        let (original, id) = fixture(source);
        for stroke in [false, true] {
            let address = Address {
                layer: if matches!(&original.tracks[0].clips[0].source, ClipSource::Lottie(_)) {
                    1
                } else {
                    0
                },
                shape: 0,
                stroke,
            };
            let original_color = paint(
                shape(&original.tracks[0].clips[0].source, address).unwrap(),
                stroke,
            )
            .unwrap()
            .original;
            let mut actual = original.clone();
            write(&mut actual, id, address, Some([7, 8, 9, 0])).unwrap();
            let mut expected = original.clone();
            let source = &mut expected.tracks[0].clips[0].source;
            let shape = match source {
                ClipSource::Svg(art) => &mut Arc::make_mut(art).shapes[0],
                ClipSource::Lottie(art) => &mut Arc::make_mut(art).layers[1].shapes[0],
                _ => unreachable!(),
            };
            if stroke {
                shape.stroke.as_mut().unwrap().paint.override_color = Some([7, 8, 9, 0]);
            } else {
                shape.fill.as_mut().unwrap().paint.override_color = Some([7, 8, 9, 0]);
            }
            assert_eq!(actual, expected);
            assert_eq!(actual.tracks[1], original.tracks[1]);
            write(&mut actual, id, address, Some(original_color)).unwrap();
            assert_eq!(actual, original, "saved original normalizes to None");
            write(&mut actual, id, address, None).unwrap();
            assert_eq!(actual, original);
            if let ClipSource::Lottie(art) = &actual.tracks[0].clips[0].source {
                let sampled = art.layers[1].paint_at(0, false, 15.0).unwrap();
                assert_eq!(sampled.color(), [128, 0, 128, 255]);
                assert_eq!(sampled.opacity, 0.75);
            }
        }
    }
    let (original, id) = fixture(ClipSource::Svg(Arc::new(svg())));
    let address = Address {
        layer: 0,
        shape: 0,
        stroke: false,
    };
    for reason in 0..8 {
        let mut actual = original.clone();
        let mut target_id = id;
        let mut slot = address;
        match reason {
            0 => target_id = ClipId(u64::MAX),
            1 => actual.tracks[1].clips[0].id = id,
            2 => actual.tracks[0].locked = true,
            3 => actual.tracks[0].clips[0].source = ClipSource::Color([255; 4]),
            4 => slot.layer = 1,
            5 => slot.shape = u64::MAX,
            6 => {
                if let ClipSource::Svg(art) = &mut actual.tracks[0].clips[0].source {
                    Arc::make_mut(art).shapes[0].fill = None;
                }
            }
            7 => {
                if let ClipSource::Svg(art) = &mut actual.tracks[0].clips[0].source {
                    let art = Arc::make_mut(art);
                    art.gradients.push(
                        SvgLinearGradient {
                            start: [0.0, 0.0],
                            end: [64.0, 0.0],
                            spread: Default::default(),
                            stops: vec![
                                SvgGradientStop {
                                    opacity: None,
                                    offset: 0.0,
                                    original: [255, 0, 0, 255],
                                    override_color: None,
                                },
                                SvgGradientStop {
                                    opacity: None,
                                    offset: 1.0,
                                    original: [0, 0, 255, 255],
                                    override_color: None,
                                },
                            ],
                        }
                        .into(),
                    );
                    art.shapes[0].fill.as_mut().unwrap().paint = SvgPaint {
                        original: [255; 4],
                        override_color: None,
                        opacity: 1.0,
                        gradient: Some(0),
                    };
                    art.validate().unwrap();
                }
            }
            _ => unreachable!(),
        }
        let before = actual.clone();
        for color in [Some([255; 4]), None] {
            assert!(
                write(&mut actual, target_id, slot, color).is_err(),
                "guard{reason}"
            );
            assert_eq!(actual, before);
        }
    }
    let mut actual = original.clone();
    if let ClipSource::Svg(art) = &mut actual.tracks[0].clips[0].source {
        Arc::make_mut(art).shapes[0]
            .fill
            .as_mut()
            .unwrap()
            .paint
            .override_color = Some([255, 0, 0, 255]);
    }
    write(&mut actual, id, address, Some([255, 0, 0, 255])).unwrap();
    assert_eq!(
        actual, original,
        "redundant legacy override is normalized explicitly"
    );
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(original))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    assert!(app.doc.editor.focus(vec![group]));
    let h = history(&app);
    assert!(
        !edits::apply(
            &mut app,
            &[op(id, [255, 0, 0, 255])],
            "Normalized equal paint"
        )
        .unwrap()
        .changed
    );
    assert_eq!(history(&app), h);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let before = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(
            &mut app,
            &[op(id, [255, 0, 0, 255])],
            "Ancestor lock before equality"
        )
        .err()
        .unwrap()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].locked = false;
        p.timeline.tracks[0].clips[0].duration = Time::from_millis(3000);
        p.timeline.tracks[0].clips[0].source_len = Some(Time::from_millis(3000));
    });
    let h = history(&app);
    assert_eq!(
        edits::apply(
            &mut app,
            &[op(id, [255, 0, 0, 255])],
            "Fixed point before equality"
        )
        .err()
        .unwrap()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].duration = Time::from_millis(2000);
        p.timeline.tracks[0].clips[0].source_len = Some(Time::from_millis(2000));
        let child = p.timeline.at_path_mut(&[group]).unwrap();
        child.tracks[0].clips[0].audio.volume.value = f32::from_bits(0x7fc00023);
        if let ClipSource::Svg(art) = &mut child.tracks[0].clips[0].source {
            Arc::make_mut(art).shapes[1].transform[0] = f64::from_bits(0x7ff8000000000023);
        }
        let mut legacy = lottie();
        if let LottieTrack::Keyframes(keys) = &mut legacy.layers[0].paint_tracks[0].color {
            keys[0].value[0] = f64::from_bits(0x7ff8000000000017);
        }
        child.tracks[1].clips[0].source = ClipSource::Lottie(Arc::new(legacy));
    });
    let before = format!("{:?}", app.root_project());
    let h = history(&app);
    assert!(
        !edits::apply(
            &mut app,
            &[
                op(id, [7, 8, 9, 255]),
                Edit::ResetArtworkPaint {
                    clip: U64(id.0),
                    layer_index: U64(0),
                    shape_index: U64(0),
                    stroke: false
                }
            ],
            "Net paint no-op"
        )
        .unwrap()
        .changed
    );
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(history(&app), h);
    assert_eq!(
        app.project().timeline.tracks[0].clips[0]
            .audio
            .volume
            .value
            .to_bits(),
        0x7fc00023
    );
    if let ClipSource::Svg(art) = &app.project().timeline.tracks[0].clips[0].source {
        assert_eq!(art.shapes[1].transform[0].to_bits(), 0x7ff8000000000023);
        assert_eq!(art.shapes[0].path[0], SvgCommand::Move([-0.0, 0.0]));
    }
    if let ClipSource::Lottie(art) = &app.project().timeline.tracks[1].clips[0].source
        && let LottieTrack::Keyframes(keys) = &art.layers[0].paint_tracks[0].color
    {
        assert_eq!(keys[0].value[0].to_bits(), 0x7ff8000000000017);
    }
}
