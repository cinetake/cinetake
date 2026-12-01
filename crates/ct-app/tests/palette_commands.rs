//! Palette dispatch uses the same edit operations as the drawers.

use ct_app::EditorApp;
use ct_app::palette_commands::{self, Command};
use ct_app::settings::Settings;
use ct_app::ui::audio_fx::{self, AudioPreset};
use ct_app::ui::visual_fx;
use ct_app::ui::visual_fx::{FxKind, FxPayload};
use ct_model::transition::TransitionKind;
use ct_model::{Clip, ClipId, ClipSource, Group, MediaId, Speed, Time, Timeline};

#[test]
fn every_effect_is_searchable_and_palette_edits_share_undo() {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let id = app
        .edit("Fixture", |p| {
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(3.0),
                    ClipSource::Color([80, 120, 180, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    app.state.selection = vec![id];
    let all = palette_commands::all();
    for kind in FxKind::ALL {
        assert!(all.contains(&Command::Visual(FxPayload::Effect(kind))));
    }
    for command in &all {
        assert!(!command.label().is_empty());
    }
    let shadow = Command::Visual(FxPayload::Effect(FxKind::Shadow));
    assert!(palette_commands::matches("Shadow").contains(&shadow));
    let before = app.project().clone();
    assert!(shadow.enabled(&app));
    shadow.execute(&mut app, &ctx);
    assert!(
        app.project()
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .shadow
            .is_some()
    );
    app.doc.editor.undo();
    assert_eq!(app.project(), &before);
    app.edit("Lock", |p| {
        p.timeline.tracks[0].locked = true;
        Ok(())
    });
    let locked = app.project().clone();
    assert!(!shadow.enabled(&app));
    shadow.execute(&mut app, &ctx);
    assert_eq!(app.project(), &locked);
}

fn mixed_selection(sources: Vec<Clip>) -> (egui::Context, EditorApp, Vec<ClipId>) {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let ids = app
        .edit("Fixture", |p| {
            let mut ids = Vec::new();
            for (track, clip) in sources.into_iter().enumerate() {
                if track >= p.timeline.tracks.len() {
                    p.timeline.add_track(track);
                }
                ids.push(p.timeline.insert_clip(track, clip)?);
            }
            p.timeline.tracks[1].locked = true;
            Ok(ids)
        })
        .unwrap();
    app.state.selection = ids.clone();
    (ctx, app, ids)
}

fn clip(source: ClipSource) -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(3.0),
        source,
        Time::ZERO,
        Some(Time::from_seconds(3.0)),
    )
}

fn color() -> Clip {
    clip(ClipSource::Color([80, 120, 180, 255]))
}

fn audio() -> Clip {
    clip(ClipSource::Media {
        media: MediaId(1),
        video_stream: None,
        audio_stream: Some(0),
    })
}

fn frozen_group() -> Clip {
    let mut timeline = Timeline::default();
    timeline.add_track(0);
    timeline.insert_clip(0, audio()).unwrap();
    let mut group = clip(ClipSource::Group(Box::new(Group::new(timeline))));
    group.speed = Speed::STILL;
    group
}

#[test]
fn visual_effects_skip_locked_and_incompatible_clips_in_one_undo_step() {
    for from_palette in [false, true] {
        let (ctx, mut app, ids) = mixed_selection(vec![color(), color(), audio(), color()]);
        let before = app.project().clone();
        let payload = FxPayload::Effect(FxKind::Shadow);
        let command = Command::Visual(payload);
        assert!(command.enabled(&app));
        if from_palette {
            command.execute(&mut app, &ctx);
        } else {
            visual_fx::apply(&mut app, &ids, payload);
        }
        for id in [ids[0], ids[3]] {
            assert!(
                app.project()
                    .timeline
                    .clip(id)
                    .unwrap()
                    .effects
                    .shadow
                    .is_some()
            );
        }
        for id in [ids[1], ids[2]] {
            assert_eq!(app.project().timeline.clip(id), before.timeline.clip(id));
        }
        app.doc.editor.undo();
        assert_eq!(app.project(), &before);

        app.state.selection = vec![ids[1], ids[2]];
        assert!(!command.enabled(&app));
        visual_fx::apply(&mut app, &[ids[1], ids[2]], payload);
        assert_eq!(app.project(), &before);
    }
}

#[test]
fn audio_effects_skip_locked_and_frozen_clips_in_one_undo_step() {
    for preset in [AudioPreset::Compressor, AudioPreset::Ducking] {
        for from_palette in [false, true] {
            let (ctx, mut app, ids) =
                mixed_selection(vec![audio(), audio(), frozen_group(), color(), audio()]);
            let before = app.project().clone();
            let command = Command::Audio(preset);
            assert!(command.enabled(&app));
            if from_palette {
                command.execute(&mut app, &ctx);
            } else {
                audio_fx::apply_to_selection(&mut app, preset);
            }
            for track in [0, 4] {
                let track = &app.project().timeline.tracks[track];
                if preset == AudioPreset::Ducking {
                    assert!(track.ducking.is_some());
                } else {
                    assert!(track.clips[0].audio.effects.compressor.is_some());
                }
            }
            for track in [1, 2, 3] {
                assert_eq!(
                    app.project().timeline.tracks[track],
                    before.timeline.tracks[track]
                );
            }
            app.doc.editor.undo();
            assert_eq!(app.project(), &before);

            app.state.selection = vec![ids[1], ids[2], ids[3]];
            assert!(!command.enabled(&app));
            audio_fx::apply_to_selection(&mut app, preset);
            assert_eq!(app.project(), &before);
        }
    }
}

#[test]
fn transitions_skip_locked_and_audio_clips_in_one_undo_step() {
    for from_palette in [false, true] {
        let (ctx, mut app, ids) = mixed_selection(vec![color(), color(), audio(), color()]);
        let before = app.project().clone();
        let command = Command::Transition(TransitionKind::Fade);
        assert!(command.enabled(&app));
        if from_palette {
            command.execute(&mut app, &ctx);
        } else {
            app.add_transition_to_selection(TransitionKind::Fade);
        }
        for id in [ids[0], ids[3]] {
            let transitions = app.project().timeline.clip(id).unwrap().transitions;
            assert_eq!(transitions.start.unwrap().kind, TransitionKind::Fade);
            assert_eq!(transitions.end.unwrap().kind, TransitionKind::Fade);
        }
        for id in [ids[1], ids[2]] {
            assert_eq!(app.project().timeline.clip(id), before.timeline.clip(id));
        }
        app.doc.editor.undo();
        assert_eq!(app.project(), &before);

        app.state.selection = vec![ids[1], ids[2]];
        assert!(!command.enabled(&app));
        app.add_transition_to_selection(TransitionKind::Fade);
        assert_eq!(app.project(), &before);
    }
}
