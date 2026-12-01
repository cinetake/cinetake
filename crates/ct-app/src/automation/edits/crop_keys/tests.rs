use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{
    Clip, Group, Project,
    animation::Easing,
    annotation::{Annotation, ShapeKind},
};
use egui::Context;

fn picture() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    )
}
fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = picture();
    clip.transform.crop.value = [-0.0; 4];
    clip.transform.crop.set_at(Time::ZERO, [-0.0; 4], true);
    clip.transform.crop.keyframes[0].easing = Easing::Linear;
    clip.transform
        .crop
        .set_at(clip.duration, [0.5, 0.25, 0.125, 0.0625], true);
    clip.transform.crop.keyframes[1].easing = Easing::Hold;
    clip.transform.position.set_at(Time(11), [17.0, 23.0], true);
    clip.transform.scale.set_at(Time(13), 1.25, true);
    clip.transform.rotation.set_at(Time(17), 12.5, true);
    clip.transform.opacity.set_at(Time(19), 0.75, true);
    clip.audio.volume.set_at(Time(31), 0.25, true);
    clip.source_in = Time(7);
    let id = timeline.insert_clip(0, clip).unwrap();
    let partner = timeline.insert_clip(1, picture()).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    (timeline, id)
}
fn operation(id: ClipId, time: Time, ppm: [u64; 4]) -> Edit {
    Edit::UpsertClipCropKey {
        clip: U64(id.0),
        time: I64(time.ticks()),
        left_ppm: U64(ppm[0]),
        top_ppm: U64(ppm[1]),
        right_ppm: U64(ppm[2]),
        bottom_ppm: U64(ppm[3]),
    }
}
fn dispatch(
    session: &mut Session,
    app: &mut EditorApp,
    ctx: &Context,
    sequence: u64,
    edit: Edit,
) -> Reply {
    let request = Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::EditBatch {
            operations: vec![edit],
        },
    };
    session.dispatch(app, ctx, request)
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}
fn recipe(clip: &Clip) -> ct_model::timed_layout::Recipe {
    use ct_model::timed_layout::*;
    // A deliberately stale observation on generated Color, never a media acquisition.
    Recipe {
        role: Role::Screen,
        local_start: Time::ZERO,
        sequence: Sequence {
            duration: clip.duration,
            options: Options::default(),
            segments: vec![Segment {
                start: Time::ZERO,
                preset: Preset::PictureInPicture,
                transition: Time::ZERO,
                easing: Easing::Hold,
            }],
        },
        baseline: Channels::capture(clip),
        expected: Channels::capture(clip),
        guard: Guard {
            source: Source {
                media: ct_model::MediaId(777),
                video_stream: Some(0),
                audio_stream: None,
            },
            source_in: clip.source_in,
            source_len: clip.source_len,
            duration: clip.duration,
            speed: clip.speed,
            canvas: [1920, 1080],
            natural_size: [1920, 1080],
            rotation: clip.transform.rotation.clone(),
        },
    }
}

#[test]
fn crop_key_channel_model_samples_zero_bits_guards_cap_and_focused_actor_admission() {
    let (original, id) = fixture();
    let mut actual = original.clone();
    assert!(!upsert(&mut actual, id, Time::ZERO, [0; 4]).unwrap());
    assert!(!remove(&mut actual, id, Time(1)).unwrap());
    assert!(same(&original, &actual));
    assert_eq!(
        actual.tracks[0].clips[0].transform.crop.keyframes[0]
            .value
            .map(f32::to_bits),
        [(-0.0_f32).to_bits(); 4]
    );
    for (wire, model, fraction) in [
        (TransitionEasing::Linear, Easing::Linear, 0.25),
        (TransitionEasing::EaseIn, Easing::EaseIn, 0.015625),
        (TransitionEasing::EaseOut, Easing::EaseOut, 0.578125),
        (TransitionEasing::EaseInOut, Easing::EaseInOut, 0.0625),
        (TransitionEasing::Hold, Easing::Hold, 0.0),
    ] {
        let mut actual = original.clone();
        assert_eq!(
            easing(&mut actual, id, Time::ZERO, wire).unwrap(),
            model != Easing::Linear
        );
        let mut expected = original.clone();
        expected.tracks[0].clips[0].transform.crop.keyframes[0].easing = model;
        assert_eq!(actual, expected);
        assert_eq!(
            actual.tracks[0].clips[0]
                .transform
                .crop
                .at(Time::from_millis(500)),
            [
                0.5 * fraction,
                0.25 * fraction,
                0.125 * fraction,
                0.0625 * fraction
            ]
        );
        assert!(!easing(&mut actual, id, Time::ZERO, wire).unwrap());
    }
    assert!(
        upsert(
            &mut actual,
            id,
            Time::from_millis(1000),
            [250000, 125000, 62500, 31250]
        )
        .unwrap()
    );
    assert_eq!(
        actual.tracks[0].clips[0].transform.crop.keyframes[1].easing,
        Easing::EaseInOut
    );
    assert!(upsert(&mut actual, id, Time::ZERO, [125000, 62500, 31250, 15625]).unwrap());
    assert_eq!(
        actual.tracks[0].clips[0].transform.crop.keyframes[0].easing,
        Easing::Linear
    );
    assert_eq!(
        actual.tracks[0].clips[0]
            .transform
            .crop
            .at(Time::from_millis(500)),
        [0.1875, 0.09375, 0.046875, 0.0234375]
    );
    for time in [Time::ZERO, Time::from_millis(1000), Time::from_millis(2000)] {
        assert!(remove(&mut actual, id, time).unwrap());
    }
    let mut expected = original.clone();
    expected.tracks[0].clips[0].transform.crop = Animatable::constant([0.5, 0.25, 0.125, 0.0625]);
    assert_eq!(
        actual, expected,
        "only crop changes; last-key promotion follows the model"
    );
    assert_eq!(
        easing(&mut actual, id, Time::ZERO, TransitionEasing::Hold),
        Err(EditError::NotFound)
    );
    for time in [Time(-1), Time::from_millis(2000) + Time(1)] {
        assert!(upsert(&mut actual, id, time, [0; 4]).is_err());
        assert!(remove(&mut actual, id, time).is_err());
        assert!(easing(&mut actual, id, time, TransitionEasing::Hold).is_err());
    }
    for ppm in [
        [950001, 0, 0, 0],
        [950000, 0, 40001, 0],
        [0, 500000, 0, 490001],
        [u64::MAX, 0, 0, 0],
    ] {
        assert!(upsert(&mut actual, id, Time::ZERO, ppm).is_err());
    }
    assert!(upsert(&mut actual, ClipId(0), Time::ZERO, [0; 4]).is_err());
    assert!(upsert(&mut actual, ClipId(u64::MAX), Time::ZERO, [0; 4]).is_err());
    for reason in 0..13 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let copy = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(copy);
            }
            2 => {
                actual.tracks[0].clips[0].source = ClipSource::Annotation(Box::new(
                    Annotation::shape(ShapeKind::Rectangle, [255; 4]),
                ))
            }
            3 => actual.tracks[0].clips[0].duration = Time::ZERO,
            4 => actual.tracks[0].clips[0].transform.crop.keyframes.reverse(),
            5 => actual.tracks[0].clips[0].transform.crop.keyframes[1].time = Time::ZERO,
            6 => actual.tracks[0].clips[0].transform.crop.keyframes[0].time = Time(-1),
            7 => {
                actual.tracks[0].clips[0].transform.crop.keyframes[1].time =
                    Time::from_millis(2000) + Time(1)
            }
            8 => actual.tracks[0].clips[0].transform.crop.value[0] = f32::NAN,
            9 => actual.tracks[0].clips[0].transform.crop.value = [0.5, 0.0, 0.5, 0.0],
            10 => actual.tracks[0].clips[0].transform.crop.keyframes[1].value[0] = 0.950001,
            11 => actual.tracks[0].clips[0].transform.crop.keyframes[1].value[2] = f32::INFINITY,
            12 => {
                let clip = &mut actual.tracks[0].clips[0];
                clip.timed_layout = Some(recipe(clip));
            }
            _ => unreachable!(),
        }
        let before = actual.clone();
        let debug = format!("{actual:?}");
        assert!(
            upsert(&mut actual, id, Time::ZERO, [0; 4]).is_err(),
            "reason{reason}"
        );
        assert!(remove(&mut actual, id, Time(1)).is_err(), "reason{reason}");
        assert!(
            easing(&mut actual, id, Time::ZERO, TransitionEasing::Linear).is_err(),
            "reason{reason}"
        );
        assert!(same(&actual, &before));
        assert_eq!(format!("{actual:?}"), debug);
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].transform.crop.keyframes.clear();
    for index in 0..65 {
        actual.tracks[0].clips[0]
            .transform
            .crop
            .set_at(Time(index), [0.0; 4], true);
    }
    assert!(upsert(&mut actual, id, Time(65), [0; 4]).is_err());
    assert!(upsert(&mut actual, id, Time(64), [950000, 40000, 40000, 950000]).unwrap());
    assert!(!easing(&mut actual, id, Time(64), TransitionEasing::EaseInOut).unwrap());
    assert!(remove(&mut actual, id, Time(64)).unwrap());
    assert!(upsert(&mut actual, id, Time(64), [0; 4]).is_err());
    assert!(remove(&mut actual, id, Time(63)).unwrap());
    assert!(upsert(&mut actual, id, Time(64), [0; 4]).unwrap());
    let mut bits = original.clone();
    bits.tracks[0].clips[0].transform.crop.value[0] = 0.0;
    assert!(
        !same(&original, &bits),
        "complete-channel comparison includes dormant base bits"
    );
    let mut bits = original.clone();
    bits.tracks[0].clips[0].transform.crop.keyframes[0].value[0] = 0.0;
    assert!(!same(&original, &bits));

    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let mut wrapper = picture();
    wrapper.start = Time::from_millis(1000);
    wrapper.source_len = Some(wrapper.duration);
    wrapper.source = ClipSource::Group(Box::new(Group::new(original)));
    let group = project.timeline.insert_clip(0, wrapper).unwrap();
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    let mut session = Session::new(&app, "owned-crop-keys-fixture".into()).unwrap();
    let before = app.root_project().clone();
    let h = history(&app);
    assert!(matches!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            1,
            operation(id, Time::ZERO, [0; 4])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    app.state.show_preferences = true;
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            2,
            operation(id, Time::ZERO, [0; 4])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    app.state.show_preferences = false;
    app.state.pending = Some(crate::app::Pending::Quit);
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            3,
            operation(id, Time::ZERO, [0; 4])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    app.state.pending = None;
    app.reopen_live_edit(None, "human crop-key edit");
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            4,
            operation(id, Time::ZERO, [0; 4])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    app.finish_live_edit();
    assert!(matches!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            5,
            operation(id, Time::ZERO, [125000, 62500, 31250, 15625])
        )
        .result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let mut expected = before;
    let timeline = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = timeline.find(id).unwrap();
    timeline.tracks[at.track].clips[at.index]
        .transform
        .crop
        .keyframes[0]
        .value = [0.125, 0.0625, 0.03125, 0.015625];
    assert_eq!(
        app.root_project(),
        &expected,
        "real current-focus edit changes only the child crop key"
    );
    app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        let wrapper = &mut project.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let before = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            6,
            operation(id, Time::ZERO, [125000, 62500, 31250, 15625])
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        project.timeline.tracks[at.track].locked = true;
    });
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            7,
            operation(id, Time::ZERO, [125000, 62500, 31250, 15625])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    let replacement = app.doc.editor.clone();
    let previous = std::mem::replace(&mut app.doc.editor, replacement);
    assert!(!session.observe(&app));
    app.doc.editor = previous;
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            8,
            operation(id, Time::ZERO, [125000, 62500, 31250, 15625])
        )
        .result
        .unwrap_err()
        .code,
        Code::Revoked
    );
}
