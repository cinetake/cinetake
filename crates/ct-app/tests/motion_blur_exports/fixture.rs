use ct_model::effects::MotionBlur;
use ct_model::{Clip, ClipSource, Easing, FrameRate, Group, Project, Speed, Time, Timeline};

pub const SIZE: [u32; 2] = [144, 72];

pub fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

pub fn moving_clip(source: ClipSource) -> Clip {
    let mut clip = Clip::new(ms(500), ms(2000), source, Time::ZERO, None);
    clip.transform.scale.value = 1.0 / 18.0;
    clip.transform
        .position
        .set_at(Time::ZERO, [-60.0, 0.0], true);
    clip.transform.position.set_at(ms(1000), [60.0, 0.0], true);
    for key in &mut clip.transform.position.keyframes {
        key.easing = Easing::Linear;
    }
    clip.effects.motion_blur = Some(MotionBlur {
        exposure: ms(900),
        include_camera: false,
        include_content: false,
    });
    clip
}

fn base() -> Project {
    let mut project = Project::default();
    project.settings.canvas = SIZE;
    project.settings.background = [0, 0, 0, 255];
    project.settings.frame_rate = FrameRate::new(30_000, 1001);
    project
}

pub fn color_project() -> Project {
    let mut project = base();
    project
        .timeline
        .insert_clip(0, moving_clip(ClipSource::Color([252, 0, 0, 255])))
        .unwrap();
    project.timeline.add_marker(ms(1000), "Motion <center>");
    project.timeline.validate().unwrap();
    project
}

/// Inner effect's owning clock: root2250ms -> local1000ms -> source1200ms.
/// The next root50ms advances that local clock100ms and the picture200ms.
pub fn nested_group_project() -> Project {
    let mut picture = Timeline::with_tracks(1);
    for (start, duration, color) in [(0, 1300, [252, 0, 0, 255]), (1300, 3700, [0, 0, 252, 255])] {
        picture
            .insert_clip(
                0,
                Clip::new(
                    ms(start),
                    ms(duration),
                    ClipSource::Color(color),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
    }
    let mut group = Group::new(picture);
    group.canvas = Some(SIZE);
    let mut moving = moving_clip(ClipSource::Group(Box::new(group)));
    moving.source_in = ms(200);
    moving.source_len = Some(ms(5000));
    moving.speed = Speed::from_factor(2.0);
    let mut local = Timeline::with_tracks(1);
    local.insert_clip(0, moving).unwrap();
    let mut wrapper = Group::new(local);
    wrapper.canvas = Some(SIZE);
    let mut wrapper = Clip::new(
        ms(2000),
        ms(1000),
        ClipSource::Group(Box::new(wrapper)),
        ms(500),
        Some(ms(2500)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let mut project = base();
    project.timeline.insert_clip(0, wrapper).unwrap();
    project.timeline.validate().unwrap();
    project
}

/// A static full-canvas group whose child moves exactly like [`moving_clip`] in the
/// root clock. Only content-inclusive blur on the group observes that motion.
pub fn content_group_project(include_content: bool) -> Project {
    let mut child = moving_clip(ClipSource::Color([252, 0, 0, 255]));
    child.effects.motion_blur = None;
    let mut inner = Timeline::with_tracks(1);
    inner.insert_clip(0, child).unwrap();
    let mut group = Group::new(inner);
    group.canvas = Some(SIZE);
    let mut clip = Clip::new(
        Time::ZERO,
        ms(3000),
        ClipSource::Group(Box::new(group)),
        Time::ZERO,
        Some(ms(3000)),
    );
    clip.effects.motion_blur = Some(MotionBlur {
        exposure: ms(900),
        include_camera: false,
        include_content,
    });
    let mut project = base();
    project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.validate().unwrap();
    project
}

/// Independent literal raster: nine disjoint8×4 rectangles, each1/9 of252.
/// No production sample_times, placement, animation evaluator or renderer is used.
pub fn expected(shift: i32, rgb: [u8; 3]) -> Vec<u8> {
    let mut rgba = [0, 0, 0, 255].repeat((SIZE[0] * SIZE[1]) as usize);
    for center in [24, 36, 48, 60, 72, 84, 96, 108, 120] {
        for y in 34..38 {
            for x in center + shift - 4..center + shift + 4 {
                if (0..144).contains(&x) {
                    let at = ((y * 144 + x) * 4) as usize;
                    rgba[at..at + 3].copy_from_slice(&rgb);
                }
            }
        }
    }
    rgba
}

pub fn same(actual: &[u8], expected: &[u8], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label} length");
    let first = actual.iter().zip(expected).position(|(a, b)| a != b);
    assert!(
        first.is_none(),
        "{label}: first differing byte {first:?}, actual/expected={:?}",
        first.map(|i| (actual[i], expected[i]))
    );
}
