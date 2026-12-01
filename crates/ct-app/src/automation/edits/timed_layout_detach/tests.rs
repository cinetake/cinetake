use super::*;
use crate::automation::protocol::U64;
use ct_model::{
    Clip, ClipSource, Easing, MediaId, Time,
    timed_layout::{Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence},
};
fn recipe(clip: &Clip) -> Recipe {
    Recipe {
        role: Role::Screen,
        sequence: Sequence {
            duration: clip.duration,
            segments: vec![Segment {
                start: Time::ZERO,
                preset: Preset::PictureInPicture,
                transition: Time::ZERO,
                easing: Easing::Hold,
            }],
            options: Options::default(),
        },
        local_start: Time::ZERO,
        baseline: Channels::capture(clip),
        expected: Channels::capture(clip),
        guard: Guard::capture(clip, [1920, 1080], [1280, 720]).unwrap(),
    }
}
#[test]
fn detach_existing_recovery_preserves_baked_manual_fields_partners_and_guards_both_before_take() {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    let mut clip = Clip::new(
        Time(19),
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(71),
            video_stream: Some(2),
            audio_stream: Some(4),
        },
        Time(37),
        Some(Time::from_millis(10000)),
    );
    clip.transform.position.set_at(Time(17), [3.0, -4.0], true);
    clip.transform.rotation.value = -0.0;
    clip.transform.opacity.set_at(Time(31), 0.75, true);
    clip.audio.volume.set_at(Time(41), 0.5, true);
    clip.audio.fade_in = Time(101);
    clip.audio.keep_pitch = false;
    clip.timed_layout = Some(recipe(&clip));
    let screen = project.timeline.insert_clip(0, clip.clone()).unwrap();
    let camera = project.timeline.insert_clip(1, clip.clone()).unwrap();
    let partner = project.timeline.insert_clip(2, clip).unwrap();
    project
        .timeline
        .link_clips(&[screen, camera, partner])
        .unwrap();
    project.timeline.tracks[2].locked = true;
    // Recovery does not requalify the current source, role, overlap or recipe.
    project.timeline.tracks[0].clips[0].source = ClipSource::Color([10, 20, 30, 255]);
    project.timeline.tracks[0].clips[0]
        .timed_layout
        .as_mut()
        .unwrap()
        .sequence
        .duration = Time(-1);
    project.timeline.tracks[1].clips[0].source = ClipSource::Media {
        media: MediaId(999),
        video_stream: None,
        audio_stream: Some(4),
    };
    project.timeline.tracks[1].clips[0]
        .timed_layout
        .as_mut()
        .unwrap()
        .role = Role::Screen;
    let original = project.clone();
    let edit = Edit::DetachTimedLayout {
        screen: U64(screen.0),
        camera: U64(camera.0),
    };
    assert_eq!(
        apply(&mut project, &edit).unwrap(),
        EditResult::DetachTimedLayout {
            screen: U64(screen.0),
            camera: U64(camera.0)
        }
    );
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].timed_layout = None;
    expected.timeline.tracks[1].clips[0].timed_layout = None;
    assert_eq!(project, expected);
    assert_eq!(
        project.timeline.tracks[0].clips[0]
            .transform
            .rotation
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert!(project.timeline.tracks[2].clips[0].timed_layout.is_some());
    assert!(!same(&original.timeline, &project.timeline));
    assert_eq!(
        apply(&mut project, &edit).unwrap(),
        EditResult::DetachTimedLayout {
            screen: U64(screen.0),
            camera: U64(camera.0)
        }
    );
    assert!(same(&expected.timeline, &project.timeline));
    for reason in 0..6 {
        let mut actual = original.clone();
        let operation = match reason {
            0 => Edit::DetachTimedLayout {
                screen: U64(0),
                camera: U64(camera.0),
            },
            1 => Edit::DetachTimedLayout {
                screen: U64(screen.0),
                camera: U64(screen.0),
            },
            2 => Edit::DetachTimedLayout {
                screen: U64(screen.0),
                camera: U64(9999),
            },
            3 => {
                actual.timeline.tracks[1].locked = true;
                edit.clone()
            }
            4 => {
                actual.timeline.tracks[2].clips[0].id = camera;
                edit.clone()
            }
            _ => {
                actual.timeline.tracks[2].clips[0].id = screen;
                edit.clone()
            }
        };
        let before = actual.clone();
        assert!(apply(&mut actual, &operation).is_err());
        assert_eq!(
            actual, before,
            "both identities/locks qualify before either take"
        );
    }
    project.timeline.tracks[2].clips[0]
        .timed_layout
        .as_mut()
        .unwrap()
        .sequence
        .options
        .padding = f32::from_bits(0x7fc01234);
    project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN;
    let copy = project.clone();
    assert_ne!(project, copy);
    assert!(
        same(&project.timeline, &copy.timeline),
        "unrelated saved NaN and untouched recipe NaN cannot turn a pure detach no-op into history"
    );
    assert_eq!(
        project.timeline.tracks[2].clips[0]
            .timed_layout
            .as_ref()
            .unwrap()
            .sequence
            .options
            .padding
            .to_bits(),
        0x7fc01234
    );
    let mut wrong = copy;
    wrong.timeline.tracks[0].id = ct_model::TrackId(999);
    assert!(!same(&project.timeline, &wrong.timeline));
}
