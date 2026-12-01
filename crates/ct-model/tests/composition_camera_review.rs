//! Independent counterprobes at integer-tick camera remapping boundaries.
use ct_model::{
    Animatable, Easing, Keyframe, Time,
    camera::{CameraView, CompositionCamera},
};

#[test]
fn rounded_internal_keys_sample_the_global_inverse_time_at_a_collision() {
    for easing in [Easing::Linear, Easing::Hold] {
        let camera = CompositionCamera {
            view: Animatable {
                value: CameraView::default(),
                keyframes: [(0, 0.2), (4, 0.3), (5, 0.4), (6, 0.5), (10, 0.6)]
                    .into_iter()
                    .map(|(time, x)| Keyframe {
                        time: Time(time),
                        value: CameraView {
                            center: [x, 0.5],
                            extent: 0.05,
                        },
                        easing,
                    })
                    .collect(),
            },
        };
        let mapped = camera.speed_range(Time::ZERO, Time(10), Time(4)).unwrap();
        assert_eq!(
            mapped.at(Time(2)),
            camera.at(Time(5)),
            "{easing:?}: output tick 2 maps to source tick 5, regardless of nearby rounded keys"
        );
    }
}
