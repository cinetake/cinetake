use super::*;
use ct_model::camera::{CameraView, CompositionCamera};
use ct_model::captions::CaptionFade;
use ct_model::timeline::LinkId;

fn multitrack(project: &mut Project, selected: ClipId) {
    while project.timeline.tracks.len() < 5 {
        project.timeline.add_track(project.timeline.tracks.len());
    }
    let original = clip_mut(project, selected);
    original.link = Some(LinkId(77));
    original.audio.volume = linear(Time::ZERO, ms(1_100), 0.1, 0.98);
    original.transform.position = Animatable {
        value: [0.0, 0.0],
        keyframes: vec![
            Keyframe {
                time: Time::ZERO,
                value: [0.0, 0.0],
                easing: Easing::Linear,
            },
            Keyframe {
                time: ms(1_100),
                value: [110.0, 0.0],
                easing: Easing::Linear,
            },
        ],
    };
    let template = original.clone();
    let mut linked = vec![selected];
    for (track, duration) in [(1, 900), (2, 1_100)] {
        let mut clip = template.clone();
        clip.duration = ms(duration);
        linked.push(project.timeline.insert_clip(track, clip).unwrap());
    }
    project.timeline.link_clips(&linked).unwrap();
    for track in 0..3 {
        let mut later = template.clone();
        later.start = ms(6_500);
        later.duration = ms(400);
        later.link = Some(LinkId(88));
        later.edit_link = None;
        later.sync_group = None;
        project.timeline.insert_clip(track, later).unwrap();
    }
    project
        .timeline
        .insert_clip(3, color(Time::ZERO, ms(6_300)))
        .unwrap();
    project.timeline.set_magnetic(3, true).unwrap();
    project
        .timeline
        .insert_clip(4, color(ms(4_950), ms(1_000)))
        .unwrap();
    project.timeline.tracks[4].locked = true;
    let caption = project
        .timeline
        .captions
        .add(ms(4_900), ms(5_900), "Retained phrase".into());
    project.timeline.captions.cue_mut(caption).unwrap().fade = Some(CaptionFade::preset(ms(1_000)));
    project.timeline.camera = Some(CompositionCamera {
        view: Animatable {
            value: CameraView {
                center: [0.3, 0.5],
                extent: 0.4,
            },
            keyframes: vec![
                Keyframe {
                    time: Time::ZERO,
                    value: CameraView {
                        center: [0.3, 0.5],
                        extent: 0.4,
                    },
                    easing: Easing::Linear,
                },
                Keyframe {
                    time: ms(10_000),
                    value: CameraView {
                        center: [0.7, 0.5],
                        extent: 0.4,
                    },
                    easing: Easing::Linear,
                },
            ],
        },
    });
    for (time, label) in [
        (5_000, "Before"),
        (5_100, "Inside"),
        (5_150, "Boundary"),
        (6_500, "After"),
    ] {
        project.timeline.add_marker(ms(time), label);
    }
}

#[test]
fn command_cuts_all_unlocked_tracks_and_preserves_retained_source_and_animation_phase() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let selected = app.state.selection[0];
    let mut project = app.root_project().clone();
    multitrack(&mut project, selected);
    replace_project(&mut app, &ctx, project, selected);
    let original = app.root_project().clone();
    ready(&mut app, &ctx);
    choose_inward(&mut app);
    crate::palette_commands::Command::SilenceReview(commands::Command::Apply)
        .execute(&mut app, &ctx);
    let timeline = &app.project().timeline;
    for (track, original_duration) in [(0, 1_000), (1, 900), (2, 1_100)] {
        let clips = &timeline.tracks[track].clips;
        let spans: Vec<_> = clips
            .iter()
            .map(|clip| (clip.start, clip.duration, clip.source_in))
            .collect();
        assert_eq!(
            spans,
            [
                (ms(5_000), ms(50), ms(500)),
                (ms(5_050), ms(original_duration - 150), ms(800)),
                (ms(6_400), ms(400), ms(500)),
            ]
        );
        for now_ms in [5_025, 5_050, 5_075, 5_500] {
            let now = ms(now_ms);
            let clip = clips
                .iter()
                .find(|clip| clip.start <= now && now < clip.end())
                .unwrap();
            let old_ms = if now_ms < 5_050 { now_ms } else { now_ms + 100 };
            assert_eq!(clip.source_time(now), ms(500 + 2 * (old_ms - 5_000)));
            let local = now - clip.start;
            near(
                clip.transform.position.at(local)[0],
                (old_ms - 5_000) as f32 * 0.1,
            );
            near(
                clip.audio.volume.at(local),
                0.1 + (old_ms - 5_000) as f32 * 0.0008,
            );
        }
    }
    for index in 0..3 {
        let group = timeline.tracks[0].clips[index].sync_group;
        assert!(group.is_some());
        assert!(
            timeline.tracks[..3]
                .iter()
                .all(|track| track.clips[index].sync_group == group)
        );
    }
    assert_ne!(
        timeline.tracks[0].clips[0].sync_group,
        timeline.tracks[0].clips[1].sync_group
    );
    assert_ne!(
        timeline.tracks[0].clips[1].sync_group,
        timeline.tracks[0].clips[2].sync_group
    );
    let magnetic: Vec<_> = timeline.tracks[3]
        .clips
        .iter()
        .map(|clip| (clip.start, clip.duration))
        .collect();
    assert_eq!(magnetic, [(Time::ZERO, ms(5_050)), (ms(5_050), ms(1_150))]);
    assert_eq!(timeline.tracks[4], original.timeline.tracks[4]);
    assert_eq!(
        timeline
            .markers
            .iter()
            .map(|marker| (marker.label.as_str(), marker.time))
            .collect::<Vec<_>>(),
        [
            ("Before", ms(5_000)),
            ("Inside", ms(5_100)),
            ("Boundary", ms(5_050)),
            ("After", ms(6_400))
        ]
    );
    let caption = &timeline.captions.cues[0];
    assert_eq!(
        (caption.start, caption.end, caption.text.as_str()),
        (ms(4_900), ms(5_800), "Retained phrase")
    );
    let old_caption = &original.timeline.captions.cues[0];
    let old_camera = original.timeline.camera.as_ref().unwrap();
    let camera = timeline.camera.as_ref().unwrap();
    for now_ms in [5_000, 5_049, 5_050, 5_075, 5_500, 5_750] {
        let now = ms(now_ms);
        let old = if now < ms(5_050) { now } else { now + ms(100) };
        near(
            caption
                .fade
                .as_ref()
                .unwrap()
                .opacity_at(now - caption.start),
            old_caption
                .fade
                .as_ref()
                .unwrap()
                .opacity_at(old - old_caption.start),
        );
        near(camera.at(now).center[0], old_camera.at(old).center[0]);
    }
    // Secondary compatibility control; explicit span/source/phase assertions above
    // remain the independent oracle rather than merely reusing the edit function.
    let mut ordinary = original.clone();
    ordinary
        .timeline
        .delete_range(ms(5_050), ms(5_150), None, true)
        .unwrap();
    assert_eq!(app.root_project(), &ordinary);
    let edited = app.root_project().clone();
    assert_one_undo(&mut app, &ctx, &original, &edited);
}
