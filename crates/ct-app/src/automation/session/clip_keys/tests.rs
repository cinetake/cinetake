use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Animatable, Clip, ClipSource, Easing, Keyframe, Project, Time};
use serde_json::json;

fn curve<T>(value: T, values: [T; 3]) -> Animatable<T> {
    Animatable {
        value,
        keyframes: values
            .into_iter()
            .zip([Time(i64::MAX), Time(-9), Time(-9)])
            .zip([Easing::Hold, Easing::EaseIn, Easing::EaseOut])
            .map(|((value, time), easing)| Keyframe {
                time,
                value,
                easing,
            })
            .collect(),
    }
}

#[test]
fn all_six_key_pages_preserve_raw_base_components_order_ticks_easing_and_bounds() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let mut saved = Clip::new(
        Time::ZERO,
        Time::from_millis(100),
        ClipSource::Color([1, 2, 3, 255]),
        Time::ZERO,
        None,
    );
    saved.transform.position = curve(
        [-0.0, f32::INFINITY],
        [[f32::NAN, -9000.0], [-0.0, f32::NEG_INFINITY], [17.0, 18.0]],
    );
    saved.transform.crop = curve(
        [-0.0, f32::NAN, -3.0, 4.0],
        [[1.0, 2.0, f32::INFINITY, -0.0], [5.0; 4], [6.0; 4]],
    );
    for channel in [
        &mut saved.transform.scale,
        &mut saved.transform.rotation,
        &mut saved.transform.opacity,
        &mut saved.audio.volume,
    ] {
        *channel = curve(-0.0, [f32::NAN, -7000.0, f32::INFINITY]);
    }
    let clip = project.timeline.insert_clip(0, saved).unwrap();
    project.timeline.tracks[0].locked = true;
    app.doc = Document::new(project, None);
    let before = format!("{:?}", app.root_project());
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let session = Session::new(&app, "raw-key-pages-token".into()).unwrap();
    for animation_channel in [
        AnimationChannel::Position,
        AnimationChannel::Scale,
        AnimationChannel::Rotation,
        AnimationChannel::Opacity,
        AnimationChannel::Crop,
        AnimationChannel::AudioGain,
    ] {
        let Outcome::ClipKeysInfo { inspection: first } = session
            .inspect_clip_keys(&app, U64(clip.0), animation_channel, 0, 1)
            .unwrap()
        else {
            panic!("raw key page expected");
        };
        assert_eq!(first.document, session.document_ref(&app));
        assert_eq!(first.clip, U64(clip.0));
        assert_eq!(first.animation_channel, animation_channel);
        assert_eq!(first.key_count, U64(3));
        assert_eq!(first.next_offset, Some(U64(1)));
        assert_eq!(first.keys.len(), 1);
        assert_eq!(first.keys[0].time, I64(i64::MAX));
        assert_eq!(first.keys[0].easing, TransitionEasing::Hold);
        let (base, key) = match animation_channel {
            AnimationChannel::Position => (
                json!({"kind":"position","value":["-0",null]}),
                json!({"kind":"position","value":[null,"-9000"]}),
            ),
            AnimationChannel::Crop => (
                json!({"kind":"crop","left":"-0","top":null,"right":"-3","bottom":"4"}),
                json!({"kind":"crop","left":"1","top":"2","right":null,"bottom":"-0"}),
            ),
            _ => (
                json!({"kind":"scalar","value":"-0"}),
                json!({"kind":"scalar","value":null}),
            ),
        };
        assert_eq!(serde_json::to_value(&first.base_value).unwrap(), base);
        assert_eq!(serde_json::to_value(&first.keys[0].value).unwrap(), key);
        let Outcome::ClipKeysInfo { inspection: tail } = session
            .inspect_clip_keys(&app, U64(clip.0), animation_channel, 1, 64)
            .unwrap()
        else {
            unreachable!();
        };
        assert_eq!(tail.base_value, first.base_value);
        assert_eq!(tail.key_count, U64(3));
        assert_eq!(tail.next_offset, None);
        assert_eq!(tail.keys.len(), 2);
        assert_eq!(tail.keys[0].time, I64(-9));
        assert_eq!(tail.keys[1].time, I64(-9));
        assert_eq!(tail.keys[0].easing, TransitionEasing::EaseIn);
        assert_eq!(tail.keys[1].easing, TransitionEasing::EaseOut);
        let tail_values = match animation_channel {
            AnimationChannel::Position => json!([
                {"kind":"position","value":["-0",null]},
                {"kind":"position","value":["17","18"]}
            ]),
            AnimationChannel::Crop => json!([
                {"kind":"crop","left":"5","top":"5","right":"5","bottom":"5"},
                {"kind":"crop","left":"6","top":"6","right":"6","bottom":"6"}
            ]),
            _ => json!([
                {"kind":"scalar","value":"-7000"},
                {"kind":"scalar","value":null}
            ]),
        };
        assert_eq!(
            serde_json::to_value(tail.keys.iter().map(|key| &key.value).collect::<Vec<_>>())
                .unwrap(),
            tail_values
        );
        if !matches!(
            animation_channel,
            AnimationChannel::Position | AnimationChannel::Crop
        ) {
            assert_eq!(
                serde_json::to_value(&tail.keys).unwrap(),
                json!([
                    {"time":"-9","value":{"kind":"scalar","value":"-7000"},"easing":"ease_in"},
                    {"time":"-9","value":{"kind":"scalar","value":null},"easing":"ease_out"}
                ])
            );
        }
        for offset in [3, u64::MAX] {
            assert!(matches!(
                session.inspect_clip_keys(&app, U64(clip.0), animation_channel, offset, 64).unwrap(),
                Outcome::ClipKeysInfo { inspection } if inspection.keys.is_empty()
                    && inspection.next_offset.is_none() && inspection.key_count == U64(3)
                    && inspection.base_value == first.base_value
            ));
        }
        for limit in [0, 65] {
            assert_eq!(
                session
                    .inspect_clip_keys(&app, U64(clip.0), animation_channel, 0, limit)
                    .unwrap_err()
                    .code,
                Code::InvalidRequest
            );
        }
    }
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(
        app.project().timeline.tracks[0].clips[0]
            .transform
            .scale
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(
        session
            .inspect_clip_keys(&app, U64(u64::MAX), AnimationChannel::Opacity, 0, 1)
            .unwrap_err()
            .code,
        Code::NotFound
    );
    app.doc.editor.apply_untracked(|project| {
        let duplicate = project.timeline.tracks[0].clips[0].clone();
        project.timeline.tracks[1].clips.push(duplicate);
    });
    assert_eq!(
        session
            .inspect_clip_keys(&app, U64(clip.0), AnimationChannel::Opacity, 0, 1)
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
}
