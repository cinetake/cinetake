//! Saved local references only; no source acquisition, rendering or normalization.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Clip, ClipSource, Group, MediaId, Project, Time,
    effects::ColorAdjust,
    timed_layout::{Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence},
};

fn fixture() -> (Timeline, ClipId, TrackId) {
    let mut timeline = Timeline::with_tracks(3);
    timeline.tracks[1].id = TrackId(901);
    timeline.tracks[1].hidden = true;
    timeline.tracks[1].locked = true;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([80, 120, 180, 255]),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained picture".into());
    clip.effects.color = Some(ColorAdjust {
        brightness: -0.0,
        ..ColorAdjust::NEUTRAL
    });
    clip.audio.volume.set_at(Time(17), 0.5, true);
    // Effects are independent of an actual saved layout recipe, including stale
    // observations: matte editing neither validates nor regenerates this slot.
    let mut media = clip.clone();
    media.source = ClipSource::Media {
        media: MediaId(9),
        video_stream: Some(0),
        audio_stream: None,
    };
    clip.timed_layout = Some(Recipe {
        role: Role::Screen,
        sequence: Sequence {
            duration: clip.duration,
            segments: vec![Segment {
                start: Time::ZERO,
                preset: Preset::ScreenOnly,
                transition: Time::ZERO,
                easing: ct_model::Easing::Linear,
            }],
            options: Options::default(),
        },
        local_start: Time::ZERO,
        baseline: Channels::capture(&clip),
        expected: Channels::capture(&clip),
        guard: Guard::capture(&media, [64, 48], [64, 48]).unwrap(),
    });
    let id = timeline.insert_clip(0, clip.clone()).unwrap();
    let partner = timeline.insert_clip(2, clip).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    timeline.add_marker(Time(23), "Retained marker");
    (timeline, id, TrackId(901))
}
fn op(id: ClipId, source: TrackId) -> Edit {
    Edit::SetClipTrackMatte {
        clip: U64(id.0),
        matte_track: U64(source.0),
        matte_mode: ClipMatteMode::Luma,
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
fn matte_resolves_exact_focused_identity_preserves_sources_layout_and_guarded_enum_noops() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (original, id, source) = fixture();
    let mut actual = original.clone();
    let mut expected = original.clone();
    expected.tracks[0].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Track(source),
        mode: ct_model::matte::MatteMode::Luma,
    });
    set(&mut actual, id, source, ClipMatteMode::Luma).unwrap();
    assert_eq!(actual, expected);
    set(&mut actual, id, source, ClipMatteMode::Luma).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(
        actual.tracks[1], original.tracks[1],
        "hidden locked empty source is read-only"
    );
    for source in [
        MatteSource::Track(TrackId(u64::MAX)),
        MatteSource::Media(MediaId(u64::MAX)),
    ] {
        actual.tracks[0].clips[0].effects.matte = Some(Matte {
            source,
            mode: ct_model::matte::MatteMode::AlphaInverted,
        });
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    clear(&mut actual, id).unwrap();
    assert!(same(&actual, &original));
    for reason in 0..7 {
        let mut bad = original.clone();
        let mut target_id = id;
        let mut source_id = source;
        match reason {
            0 => target_id = ClipId(u64::MAX),
            1 => bad.tracks[2].clips[0].id = id,
            2 => bad.tracks[0].locked = true,
            3 => {
                bad.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(7),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            4 => source_id = bad.tracks[0].id,
            5 => source_id = TrackId(1_000_000),
            6 => bad.tracks[2].id = source,
            _ => unreachable!(),
        }
        let before = bad.clone();
        assert!(
            set(&mut bad, target_id, source_id, ClipMatteMode::Alpha).is_err(),
            "guard{reason}"
        );
        assert_eq!(bad, before);
        if reason < 4 {
            assert!(clear(&mut bad, target_id).is_err());
            assert_eq!(bad, before);
        }
    }
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(2);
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
    project.timeline.tracks[1].id = TrackId(802); // Root-only TrackId is not a local fallback.
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    assert!(app.doc.editor.focus(vec![group]));
    let before = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[op(id, TrackId(802))], "No root track fallback")
            .err()
            .unwrap()
            .code,
        Code::NotFound
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    assert!(
        edits::apply(&mut app, &[op(id, source)], "Local matte")
            .unwrap()
            .changed
    );
    let changed = app.root_project().clone();
    let h = history(&app);
    assert!(
        !edits::apply(&mut app, &[op(id, source)], "Equal matte")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), h);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[op(id, source)], "Locked ancestor equal matte")
            .err()
            .unwrap()
            .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), h);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = false);
    assert_eq!(app.root_project(), &changed);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].duration = Time::from_millis(3000);
        p.timeline.tracks[0].clips[0].source_len = Some(Time::from_millis(3000));
    });
    let stale = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[op(id, source)], "Fixed-point before equality")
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
            &[Edit::ClearClipMatte { clip: U64(id.0) }, op(id, source)],
            "Net matte no-op with unrelated NaN"
        )
        .unwrap()
        .changed
    );
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(history(&app), h);
    let clip = &app.project().timeline.tracks[0].clips[0];
    assert_eq!(clip.audio.volume.value.to_bits(), 0x7fc00023);
    assert_eq!(
        clip.effects.color.as_ref().unwrap().brightness.to_bits(),
        (-0.0_f32).to_bits()
    );
}
