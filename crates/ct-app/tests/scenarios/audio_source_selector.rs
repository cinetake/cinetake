//! Actual source choices in the inspector; native playback and user settings stay off.
use super::*;
use ct_model::annotation::AudioVisualizerSource as Source;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Group, Time, Timeline, TrackId};
use egui::accesskit::Role;

pub enum Kind {
    Bars,
    Waveform,
    Spectrum,
}

impl Kind {
    fn annotation(&self) -> Annotation {
        match self {
            Self::Bars => Annotation::audio_level_bars(),
            Self::Waveform => Annotation::audio_waveform(),
            Self::Spectrum => Annotation::audio_spectrum(),
        }
    }
    fn name(&self) -> &'static str {
        match self {
            Self::Bars => "bars",
            Self::Waveform => "waveform",
            Self::Spectrum => "spectrum",
        }
    }
}

fn source(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) -> Source {
    let ClipSource::Annotation(value) = &app(h).project().timeline.clip(id).unwrap().source else {
        panic!("the selected clip remains an annotation")
    };
    value.audio_source
}

fn open(h: &mut Harness<'static, Option<EditorApp>>) {
    let label = ct_i18n::tr("audio-source-select");
    h.get_by_role_and_label(Role::ComboBox, &label)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, &label).click();
    h.run_steps(3);
    h.run_idle();
}

fn choose(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId, label: &str, expected: Source) {
    let before = app(h).root_project().clone();
    let history = app(h).doc.editor.undo_id();
    let previous = source(h, id);
    assert_ne!(previous, expected);
    open(h);
    h.get_by_role_and_label(Role::Button, label).scroll_to_me();
    h.run_steps(2);
    h.run_idle();
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_idle();
    assert_eq!(source(h, id), expected);
    assert!(!app(h).player.is_playing());
    let changed = app(h).root_project().clone();
    app(h).state.run(Action::Undo);
    // Undo retires and rebuilds the selected source's asynchronous analysis.
    // Observe its completion before asking the UI to stop repainting.
    run_until(h, |app| !app.composition_levels.is_waiting());
    h.run_idle();
    assert_eq!(
        app(h).root_project(),
        &before,
        "one source choice is exactly one Undo"
    );
    assert_eq!(app(h).doc.editor.undo_id(), history);
    assert_eq!(source(h, id), previous);
    app(h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(h).root_project(), &changed);
    assert_eq!(source(h, id), expected);
}

pub fn flow(kind: Kind) {
    let file = generate_fixture(
        "phase13-source-selector.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=0.25*sin(2*PI*843.75*t)|0.0625*sin(2*PI*1968.75*t):s=48000:d=2",
            "-c:a",
            "pcm_f32le",
        ],
    );
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).edit("Generated source selector fixture", |p| {
        p.settings.canvas = [640, 360];
        p.timeline.add_track(2);
        p.timeline.add_track(3);
        p.timeline.tracks[0].name = Some("Voice".into());
        p.timeline.tracks[1].name = Some("Music".into());
        p.timeline.tracks[1].volume = 0.25;
        p.timeline.tracks[2].name = None;
        p.timeline.tracks[3].name = Some("Visualizer".into());
        Ok(())
    });
    app(&mut h).import_files(vec![file]);
    run_until(&mut h, |app| !app.project().media.is_empty());
    let media = app(&mut h).project().media[0].id;
    app(&mut h).add_media_to_timeline(media, 0, Time::ZERO);
    app(&mut h).add_media_to_timeline(media, 1, Time::ZERO);
    let id = app(&mut h)
        .add_annotation(kind.annotation(), Some(3), Time::ZERO)
        .unwrap();
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.playhead = Time::from_millis(200);
    h.run_idle();
    assert!(
        h.query_by_role_and_label(Role::ComboBox, "Audio source")
            .is_some(),
        "every audio visualizer needs an accessible source selector"
    );
    assert_eq!(source(&mut h, id), Source::Composition);
    let tracks: Vec<_> = app(&mut h)
        .project()
        .timeline
        .tracks
        .iter()
        .map(|track| track.id)
        .collect();
    choose(&mut h, id, "Music", Source::TrackPreMaster(tracks[1]));
    let unnamed = ct_i18n::tr!("timeline-track", index = 3i64);
    choose(&mut h, id, &unnamed, Source::TrackPreMaster(tracks[2]));
    choose(&mut h, id, "Visualizer", Source::TrackPreMaster(tracks[3]));
    choose(
        &mut h,
        id,
        &ct_i18n::tr("audio-source-unbound"),
        Source::Unbound,
    );
    choose(
        &mut h,
        id,
        &ct_i18n::tr("audio-source-composition"),
        Source::Composition,
    );
    let unchanged = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    open(&mut h);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("audio-source-composition"))
        .click();
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &unchanged);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        history,
        "reselecting the source is not an edit"
    );

    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        if source(&mut h, id) != Source::Composition {
            choose(
                &mut h,
                id,
                &ct_i18n::tr("audio-source-composition"),
                Source::Composition,
            );
        }
        choose(&mut h, id, "Music", Source::TrackPreMaster(tracks[1]));
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, &ct_i18n::tr("audio-source-select"))
                .value()
                .as_deref(),
            Some("Music")
        );
        open(&mut h);
        assert!(
            h.query_by_role_and_label(Role::Button, &ct_i18n::tr("audio-source-composition"))
                .is_some()
        );
        assert!(
            h.query_by_role_and_label(Role::Button, &ct_i18n::tr("audio-source-unbound"))
                .is_some()
        );
        assert!(
            h.query_by_role_and_label(Role::Button, &ct_i18n::tr!("timeline-track", index = 3i64))
                .is_some()
        );
        screenshot(
            &mut h,
            &format!("phase13-audio-selector-{}-{suffix}", kind.name()),
        );
        h.key_press(Key::Escape);
        h.run_idle();
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    let before_favorite = app(&mut h).root_project().clone();
    ct_app::ui::annotations::commands::Command::SaveFavorite.execute(app(&mut h));
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .settings
            .favorite_annotations
            .last()
            .unwrap()
            .audio_source,
        Source::Unbound
    );
    assert_eq!(
        app(&mut h).root_project(),
        &before_favorite,
        "portable favorite never rewrites a local binding"
    );
    nested(&mut h, &kind);
}

fn nested(h: &mut Harness<'static, Option<EditorApp>>, kind: &Kind) {
    let mut child = Timeline::with_tracks(2);
    child.tracks[0].name = Some("Inner audio".into());
    child.tracks[1].name = Some("Inner visual".into());
    let target: TrackId = child.tracks[0].id;
    let id = child
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(kind.annotation())),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = app(h)
        .edit("Generated local source namespace", |project| {
            let index = project.timeline.tracks.len();
            project.timeline.add_track(index);
            project.timeline.insert_clip(
                index,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(2.0),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_seconds(2.0)),
                ),
            )
        })
        .unwrap();
    ct_app::ui::groups::open(app(h), group);
    app(h).state.selection = vec![id];
    h.run_idle();
    open(h);
    assert!(
        h.query_by_role_and_label(Role::Button, "Inner audio")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "Inner visual")
            .is_some()
    );
    assert!(h.query_by_role_and_label(Role::Button, "Voice").is_none());
    assert!(h.query_by_role_and_label(Role::Button, "Music").is_none());
    h.key_press(Key::Escape);
    h.run_idle();
    choose(h, id, "Inner audio", Source::TrackPreMaster(target));
    ct_app::ui::groups::navigate(app(h), vec![]);
    h.run_idle();
    assert!(app(h).doc.editor.path().is_empty());
}
