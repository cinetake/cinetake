use super::*;
use crate::automation::protocol::U64;
use ct_model::{
    Clip, Time,
    svg::{
        SvgArtwork, SvgCap, SvgFill, SvgGradientSpread, SvgGradientStop, SvgJoin,
        SvgLinearGradient, SvgPaint, SvgRadialGradient, SvgShape, SvgStroke,
    },
};

fn set(clip: u64, shape: u64, stroke: bool, stop: u64, color: [u8; 4]) -> Edit {
    Edit::SetSvgGradientStopColor {
        clip: U64(clip),
        shape_index: U64(shape),
        stroke,
        stop_index: U64(stop),
        color,
    }
}
fn reset(clip: u64, shape: u64, stroke: bool, stop: u64) -> Edit {
    Edit::ResetSvgGradientStopColor {
        clip: U64(clip),
        shape_index: U64(shape),
        stroke,
        stop_index: U64(stop),
    }
}
fn source(timeline: &Timeline, track: usize) -> &Arc<SvgArtwork> {
    let ClipSource::Svg(source) = &timeline.tracks[track].clips[0].source else {
        unreachable!()
    };
    source
}

#[test]
fn svg_gradient_color_slots_preserve_nan_geometry_radial_fields_shared_table_coupling_and_copy_on_write()
 {
    let paint = SvgPaint {
        original: [255; 4],
        override_color: None,
        opacity: f32::from_bits(0x7fc00029),
        gradient: Some(0),
    };
    let shape = SvgShape {
        path: Vec::new(),
        transform: [f64::INFINITY; 6],
        fill: Some(SvgFill {
            paint,
            even_odd: true,
        }),
        stroke: Some(SvgStroke {
            paint,
            width: -0.0,
            cap: SvgCap::Round,
            join: SvgJoin::Bevel,
            miter_limit: f64::NAN,
            dash: None,
        }),
    };
    let stop = SvgGradientStop {
        offset: f64::from_bits(0x7ff8000000000041),
        original: [1, 2, 3, 255],
        override_color: None,
        opacity: Some(-0.0),
    };
    let artwork = Arc::new(SvgArtwork {
        name: "Literal source".into(),
        viewport: [0, 0],
        shapes: vec![shape.clone(), shape],
        clip_rects: Vec::new(),
        opacity_groups: Vec::new(),
        gradients: vec![
            SvgLinearGradient {
                start: [f64::NAN, -0.0],
                end: [f64::INFINITY; 2],
                spread: SvgGradientSpread::Reflect,
                stops: vec![stop, stop],
            }
            .into(),
            SvgRadialGradient {
                center: [-0.0, 7.0],
                radius: 13.0,
                focal: Some([1.0, -0.0]),
                spread: SvgGradientSpread::Repeat,
                stops: vec![SvgGradientStop {
                    offset: 0.0,
                    original: [8, 9, 10, 255],
                    override_color: Some([4, 5, 6, 0]),
                    opacity: Some(0.25),
                }],
            }
            .into(),
        ],
    });
    let mut timeline = Timeline::with_tracks(2);
    let mut ids = Vec::new();
    for track in 0..2 {
        ids.push(
            timeline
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
        timeline.tracks[track].clips[0].source = ClipSource::Svg(artwork.clone());
    }
    let id = ids[0].0;
    let green = [0, 255, 0, 255];
    let before = format!("{:?}", timeline);
    let net = vec![set(id, 0, false, 0, green), reset(id, 1, true, 0)];
    assert_eq!(
        unchanged(&timeline, &net).unwrap().unwrap().len(),
        2,
        "both paint addresses resolve the same saved table slot"
    );
    assert_eq!(format!("{:?}", timeline), before);
    assert!(Arc::ptr_eq(source(&timeline, 0), &artwork));
    apply(&mut timeline, &set(id, 0, false, 0, green)).unwrap();
    assert!(!Arc::ptr_eq(source(&timeline, 0), &artwork));
    assert!(Arc::ptr_eq(source(&timeline, 1), &artwork));
    assert_eq!(
        source(&timeline, 0).gradients[0].stops()[0].override_color,
        Some(green)
    );
    assert_eq!(artwork.gradients[0].stops()[0].override_color, None);
    for shape in &source(&timeline, 0).shapes {
        assert_eq!(shape.fill.unwrap().paint.gradient, Some(0));
        assert_eq!(shape.stroke.unwrap().paint.gradient, Some(0));
    }
    let mut restored = timeline.clone();
    let ClipSource::Svg(art) = &mut restored.tracks[0].clips[0].source else {
        unreachable!()
    };
    Arc::make_mut(art).gradients[0].stops_mut()[0].override_color = None;
    assert_eq!(
        format!("{:?}", restored),
        before,
        "only one saved override changed"
    );
    assert_eq!(
        source(&timeline, 0).gradients[0].stops()[0]
            .offset
            .to_bits(),
        0x7ff8000000000041
    );
    assert_eq!(
        source(&timeline, 0).gradients[0].stops()[0]
            .opacity
            .unwrap()
            .to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(
        source(&timeline, 0).shapes[0]
            .fill
            .unwrap()
            .paint
            .opacity
            .to_bits(),
        0x7fc00029
    );
    assert!(
        unchanged(&timeline, &[set(id, 1, true, 0, green)])
            .unwrap()
            .is_some()
    );
    apply(&mut timeline, &set(id, 1, true, 0, [1, 2, 3, 255])).unwrap();
    assert_eq!(
        source(&timeline, 0).gradients[0].stops()[0].override_color,
        None,
        "original-color normalization"
    );
    let ClipSource::Svg(art) = &mut timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    Arc::make_mut(art).shapes[1]
        .stroke
        .as_mut()
        .unwrap()
        .paint
        .gradient = Some(1);
    apply(&mut timeline, &reset(id, 1, true, 0)).unwrap();
    assert_eq!(
        source(&timeline, 0).gradients[1].stops()[0].override_color,
        None,
        "Reset repairs a legacy nonopaque override without touching authored opacity"
    );
    assert_eq!(
        source(&timeline, 0).gradients[1].as_radial().unwrap().focal,
        Some([1.0, -0.0])
    );
    assert_eq!(
        source(&timeline, 0).gradients[1].stops()[0].opacity,
        Some(0.25)
    );
    let stable = format!("{:?}", timeline);
    for edit in [
        set(id, 0, false, 0, [1, 2, 3, 254]),
        set(id, u64::MAX, false, 0, green),
        reset(id, 0, false, u64::MAX),
        reset(u64::MAX, 0, false, 0),
    ] {
        assert!(apply(&mut timeline, &edit).is_err());
        assert_eq!(format!("{:?}", timeline), stable);
    }
    timeline.tracks[0].locked = true;
    assert!(matches!(
        apply(&mut timeline, &reset(id, 0, false, 0)),
        Err(EditError::Locked)
    ));
    assert_eq!(
        unchanged(&timeline, &[reset(id, 0, false, 0)])
            .unwrap_err()
            .code,
        Code::Locked
    );
    timeline.tracks[0].locked = false;
    let duplicate = timeline.tracks[0].clips[0].clone();
    timeline.tracks[1].clips.push(duplicate);
    assert!(matches!(
        apply(&mut timeline, &reset(id, 0, false, 0)),
        Err(EditError::UnsupportedGroup(_))
    ));
    timeline.tracks[1].clips.pop();
    timeline.tracks[0].clips[0].source = ClipSource::Color([1; 4]);
    assert!(matches!(
        apply(&mut timeline, &reset(id, 0, false, 0)),
        Err(EditError::NotFound)
    ));
}
