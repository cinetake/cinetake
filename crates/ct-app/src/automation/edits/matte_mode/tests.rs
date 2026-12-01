//! Mode is independent of existing source identity, availability and layout.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Clip, ClipSource, Easing, Group, MediaId, Project, Time, TrackId,
    effects::ColorAdjust,
    matte::{Matte, MatteMode, MatteSource},
    timed_layout,
};

fn recipe(clip: &Clip) -> timed_layout::Recipe {
    let channels = timed_layout::Channels::capture(clip);
    timed_layout::Recipe {
        role: timed_layout::Role::Screen,
        local_start: Time::ZERO,
        sequence: timed_layout::Sequence {
            duration: clip.duration,
            options: timed_layout::Options::default(),
            segments: vec![timed_layout::Segment {
                start: Time::ZERO,
                preset: timed_layout::Preset::ScreenOnly,
                transition: Time::ZERO,
                easing: Easing::Linear,
            }],
        },
        baseline: channels.clone(),
        expected: channels,
        guard: timed_layout::Guard {
            source: timed_layout::Source {
                media: MediaId(7),
                video_stream: Some(0),
                audio_stream: None,
            },
            source_in: clip.source_in,
            source_len: clip.source_len,
            duration: clip.duration,
            speed: clip.speed,
            canvas: [64, 48],
            natural_size: [64, 48],
            rotation: clip.transform.rotation.clone(),
        },
    }
}
fn fixture() -> (Timeline, ClipId) {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained saved picture".into());
    clip.effects.color = Some(ColorAdjust {
        brightness: -0.0,
        ..ColorAdjust::NEUTRAL
    });
    clip.transform.position.set_at(Time(13), [-0.0, 23.0], true);
    clip.audio.volume.set_at(Time(17), 0.25, true);
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(u64::MAX)),
        mode: MatteMode::Alpha,
    });
    clip.timed_layout = Some(recipe(&clip));
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline.insert_clip(0, clip.clone()).unwrap();
    let partner = timeline.insert_clip(1, clip).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    timeline.add_marker(Time(23), "Retained marker");
    (timeline, id)
}
fn op(id: ClipId, mode: ClipMatteMode) -> Edit {
    Edit::SetClipMatteMode {
        clip: U64(id.0),
        matte_mode: mode,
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
fn matte_mode_preserves_all_source_enums_ids_layout_and_guarded_complete_slot_noops() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (original, id) = fixture();
    let sources = [
        MatteSource::Track(TrackId(0)),
        MatteSource::Track(TrackId(u64::MAX)),
        MatteSource::Track(original.tracks[0].id),
        MatteSource::Track(TrackId(901)),
        MatteSource::Media(MediaId(0)),
        MatteSource::Media(MediaId(u64::MAX)),
        MatteSource::Media(MediaId(901)),
    ];
    for source in sources {
        for mode in [
            ClipMatteMode::Alpha,
            ClipMatteMode::AlphaInverted,
            ClipMatteMode::Luma,
            ClipMatteMode::LumaInverted,
        ] {
            let mut actual = original.clone();
            actual.tracks[0].clips[0]
                .effects
                .matte
                .as_mut()
                .unwrap()
                .source = source;
            let before = actual.clone();
            let mut expected = before.clone();
            expected.tracks[0].clips[0]
                .effects
                .matte
                .as_mut()
                .unwrap()
                .mode = mode.into();
            set(&mut actual, id, mode).unwrap();
            assert_eq!(actual, expected);
            assert_eq!(
                actual.tracks[0].clips[0].effects.matte.unwrap().source,
                source
            );
            assert_eq!(
                actual.tracks[0].clips[0].timed_layout,
                before.tracks[0].clips[0].timed_layout
            );
            assert_eq!(actual.tracks[1], before.tracks[1]);
            assert_eq!(
                actual.tracks[0].clips[0]
                    .effects
                    .color
                    .as_ref()
                    .unwrap()
                    .brightness
                    .to_bits(),
                (-0.0_f32).to_bits()
            );
            let bytes = serde_json::to_vec(&actual).unwrap();
            set(&mut actual, id, mode).unwrap();
            assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
        }
    }
    for reason in 0..5 {
        let mut actual = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => actual.tracks[1].clips[0].id = id,
            2 => actual.tracks[0].locked = true,
            3 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(8),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            4 => actual.tracks[0].clips[0].effects.matte = None,
            _ => {}
        }
        let before = actual.clone();
        let error = set(&mut actual, target, ClipMatteMode::Alpha)
            .err()
            .unwrap();
        if reason == 0 || reason == 4 {
            assert_eq!(error, EditError::NotFound);
        }
        assert_eq!(actual, before, "guard{reason}");
    }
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
    let original = app.root_project().clone();
    let h = history(&app);
    assert!(
        !edits::apply(
            &mut app,
            &[op(id, ClipMatteMode::Alpha)],
            "Equal saved mode"
        )
        .unwrap()
        .changed
    );
    assert_eq!(history(&app), h);
    assert_eq!(app.root_project(), &original);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(
            &mut app,
            &[op(id, ClipMatteMode::Alpha)],
            "Ancestor lock before equality"
        )
        .err()
        .unwrap()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].locked = false;
        p.timeline.tracks[0].clips[0].duration = Time::from_millis(3000);
        p.timeline.tracks[0].clips[0].source_len = Some(Time::from_millis(3000));
    });
    let stale = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(
            &mut app,
            &[op(id, ClipMatteMode::Alpha)],
            "Fixed point before equality"
        )
        .err()
        .unwrap()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale);
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].duration = Time::from_millis(2000);
        p.timeline.tracks[0].clips[0].source_len = Some(Time::from_millis(2000));
        p.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
            .audio
            .volume
            .value = f32::from_bits(0x7fc00023);
    });
    let before = format!("{:?}", app.root_project());
    let h = history(&app);
    assert!(
        !edits::apply(
            &mut app,
            &[op(id, ClipMatteMode::Luma), op(id, ClipMatteMode::Alpha)],
            "Net saved mode no-op"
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
}
