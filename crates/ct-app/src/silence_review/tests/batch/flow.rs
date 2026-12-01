use super::*;
use ct_model::behavior::{Behavior, BehaviorKind, BehaviorPhase};
use ct_model::captions::CaptionFade;
use ct_model::motion::MotionPath;
use ct_model::{Animatable, Easing};

#[test]
fn marks_keep_exact_inward_ranges_until_explicit_update_remove_or_clear() {
    let fixture = fixture::BatchFixture::new();
    let (ctx, mut app) = setup(&fixture);
    analyzed(&mut app, &ctx);
    let before = super::super::history(&app);
    mark(&mut app, 0, ms(5_050)..ms(5_150));
    select(&mut app, 2);
    assert_eq!(marks(&app), [(0, ms(5_050)..ms(5_150))]);
    select(&mut app, 0);
    assert_eq!(
        marks(&app),
        [(0, ms(5_050)..ms(5_150))],
        "selecting a row cannot widen an included cut"
    );
    assert!(adjust(&mut app, true, ms(5_070)));
    assert!(adjust(&mut app, false, ms(5_130)));
    assert_eq!(marks(&app), [(0, ms(5_050)..ms(5_150))]);
    mark_current(&mut app).unwrap();
    assert_eq!(marks(&app), [(0, ms(5_070)..ms(5_130))]);
    assert_eq!(remove_current(&mut app), Ok(true));
    assert_eq!(remove_current(&mut app), Ok(false));
    assert_eq!(can_apply(&app), Err(BatchError::Empty));
    two_marks(&mut app);
    clear_marked(&mut app);
    clear_marked(&mut app);
    assert_eq!(marked_count(&app), 0);
    assert_eq!(super::super::history(&app), before);
}

#[test]
fn descending_batch_keeps_unmarked_audio_and_linked_animation_clocks_with_one_undo() {
    let fixture = fixture::BatchFixture::new();
    let (ctx, mut app) = setup(&fixture);
    let selected = app.state.selection[0];
    let mut project = app.root_project().clone();
    while project.timeline.tracks.len() < 5 {
        project.timeline.add_track(project.timeline.tracks.len());
    }
    let original = project.timeline.clip(selected).unwrap().clone();
    let mut ids = vec![selected];
    for track in 1..3 {
        ids.push(
            project
                .timeline
                .insert_clip(track, original.clone())
                .unwrap(),
        );
    }
    project.timeline.link_clips(&ids).unwrap();
    for id in &ids {
        let at = project.timeline.find(*id).unwrap();
        let clip = &mut project.timeline.tracks[at.track].clips[at.index];
        clip.link = Some(ct_model::timeline::LinkId(77));
        clip.sync_group = Some(ct_model::timeline::SyncGroupId(77));
        clip.transform.motion_path =
            Some(MotionPath::new(vec![[0.0, 0.0], [200.0, 40.0]], ms(2_000)));
        clip.transform.behaviors.push(Behavior::new(
            BehaviorKind::Pulse,
            BehaviorPhase::During,
            ms(2_000),
        ));
    }
    project
        .timeline
        .insert_clip(3, color(Time::ZERO, ms(7_500)))
        .unwrap();
    project.timeline.set_magnetic(3, true).unwrap();
    project
        .timeline
        .insert_clip(4, color(ms(4_900), ms(2_500)))
        .unwrap();
    project.timeline.tracks[4].locked = true;
    let caption = project
        .timeline
        .captions
        .add(ms(4_900), ms(7_300), "Keep caption phase".into());
    project.timeline.captions.cue_mut(caption).unwrap().fade =
        Some(CaptionFade::with_durations(ms(2_400), ms(700), ms(600)).unwrap());
    let mut camera = ct_model::camera::CompositionCamera {
        view: Animatable::constant(ct_model::camera::CameraView {
            center: [0.3, 0.5],
            extent: 0.4,
        }),
    };
    camera.view.set_at(
        Time::ZERO,
        ct_model::camera::CameraView {
            center: [0.3, 0.5],
            extent: 0.4,
        },
        true,
    );
    camera.view.set_at(
        ms(8_000),
        ct_model::camera::CameraView {
            center: [0.7, 0.5],
            extent: 0.4,
        },
        true,
    );
    for key in &mut camera.view.keyframes {
        key.easing = Easing::Linear;
    }
    project.timeline.camera = Some(camera);
    for (at, label) in [(5_000, "Before"), (6_000, "Unmarked"), (7_500, "After")] {
        project.timeline.add_marker(ms(at), label);
    }
    replace(&mut app, &ctx, project, selected);
    let original = app.root_project().clone();
    analyzed(&mut app, &ctx);
    two_marks(&mut app);
    // The current row is intentionally unmarked at application time.
    select(&mut app, 1);
    apply_marked(&mut app).unwrap();
    let timeline = &app.project().timeline;
    for track in 0..3 {
        assert_eq!(
            timeline.tracks[track]
                .clips
                .iter()
                .map(|c| (c.start, c.duration, c.source_in))
                .collect::<Vec<_>>(),
            [
                (ms(5_000), ms(50), ms(500)),
                (ms(5_050), ms(1_700), ms(800)),
                (ms(6_750), ms(50), ms(4_400))
            ]
        );
        for (now, old) in [
            (5_025, 5_025),
            (5_100, 5_200),
            (5_900, 6_000),
            (6_775, 6_975),
        ] {
            let clip = timeline.tracks[track]
                .clips
                .iter()
                .find(|c| c.contains(ms(now)))
                .unwrap();
            assert_eq!(clip.source_time(ms(now)), ms(500 + 2 * (old - 5_000)));
            let prior = &original.timeline.tracks[track].clips[0];
            let a = clip
                .transform
                .motion_path
                .as_ref()
                .unwrap()
                .at(ms(now) - clip.start);
            let b = prior
                .transform
                .motion_path
                .as_ref()
                .unwrap()
                .at(ms(old) - prior.start);
            assert!((a[0] - b[0]).abs() < 0.0001 && (a[1] - b[1]).abs() < 0.0001);
            let a = ct_model::behavior::sample(&clip.transform.behaviors, ms(now) - clip.start);
            let b = ct_model::behavior::sample(&prior.transform.behaviors, ms(old) - prior.start);
            assert!((a.scale - b.scale).abs() < 0.0001);
        }
    }
    for part in 0..3 {
        assert!(timeline.tracks[0].clips[part].sync_group.is_some());
        assert!(
            timeline.tracks[..3]
                .iter()
                .all(|track| track.clips[part].sync_group
                    == timeline.tracks[0].clips[part].sync_group)
        );
    }
    assert_eq!(timeline.tracks[4], original.timeline.tracks[4]);
    assert_eq!(
        timeline.tracks[3]
            .clips
            .iter()
            .map(|c| (c.start, c.duration))
            .collect::<Vec<_>>(),
        [
            (Time::ZERO, ms(5_050)),
            (ms(5_050), ms(1_700)),
            (ms(6_750), ms(550))
        ]
    );
    assert_eq!(
        timeline
            .markers
            .iter()
            .map(|m| (m.label.as_str(), m.time))
            .collect::<Vec<_>>(),
        [
            ("Before", ms(5_000)),
            ("Unmarked", ms(5_900)),
            ("After", ms(7_300))
        ]
    );
    let caption = &timeline.captions.cues[0];
    assert_eq!((caption.start, caption.end), (ms(4_900), ms(7_100)));
    for (now, old) in [
        (5_025, 5_025),
        (5_100, 5_200),
        (5_900, 6_000),
        (6_775, 6_975),
    ] {
        let prior = &original.timeline.captions.cues[0];
        assert!(
            (caption
                .fade
                .as_ref()
                .unwrap()
                .opacity_at(ms(now) - caption.start)
                - prior
                    .fade
                    .as_ref()
                    .unwrap()
                    .opacity_at(ms(old) - prior.start))
            .abs()
                < 0.0001
        );
        assert!(
            (timeline.camera.as_ref().unwrap().at(ms(now)).center[0]
                - original
                    .timeline
                    .camera
                    .as_ref()
                    .unwrap()
                    .at(ms(old))
                    .center[0])
                .abs()
                < 0.0001
        );
    }
    let after = app.root_project().clone();
    assert_eq!(app.state.playhead, ms(5_050));
    assert_eq!(app.state.timeline.range, None);
    assert_eq!(marked_count(&app), 0);
    assert_eq!(app.silence_review.phase(), Phase::Stale);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &after);
}

#[test]
fn focused_retimed_group_batch_keeps_outer_window_and_root_siblings() {
    let fixture = fixture::BatchFixture::new();
    let (ctx, mut app) = setup(&fixture);
    let child = app.state.selection[0];
    let mut root = app.root_project().clone();
    let inner = std::mem::take(&mut root.timeline);
    root.timeline.add_track(0);
    root.timeline.add_track(1);
    let mut wrapper = Clip::new(
        ms(30_000),
        ms(3_000),
        ClipSource::Group(Box::new(ct_model::Group::new(inner))),
        ms(1_000),
        Some(ms(7_000)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let group = root.timeline.insert_clip(0, wrapper).unwrap();
    root.timeline
        .insert_clip(1, color(ms(35_000), ms(1_000)))
        .unwrap();
    replace(&mut app, &ctx, root, group);
    crate::ui::groups::open(&mut app, group);
    app.state.selection = vec![child];
    analyzed(&mut app, &ctx);
    two_marks(&mut app);
    let original = app.root_project().clone();
    apply_marked(&mut app).unwrap();
    let after = app.root_project().clone();
    let a = after.timeline.clip(group).unwrap();
    let b = original.timeline.clip(group).unwrap();
    assert_eq!(
        (a.start, a.duration, a.source_in, a.source_len, a.speed),
        (b.start, b.duration, b.source_in, b.source_len, b.speed)
    );
    assert_eq!(after.timeline.tracks[1], original.timeline.tracks[1]);
    assert_eq!(
        app.project().timeline.tracks[0]
            .clips
            .iter()
            .map(|c| (c.start, c.duration, c.source_in))
            .collect::<Vec<_>>(),
        [
            (ms(5_000), ms(50), ms(500)),
            (ms(5_050), ms(1_700), ms(800)),
            (ms(6_750), ms(50), ms(4_400))
        ]
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &after);
}
