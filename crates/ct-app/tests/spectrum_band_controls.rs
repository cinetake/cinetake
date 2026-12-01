//! Palette dispatch, favorites, history and local/ancestor lock guards.
use ct_app::{EditorApp, document::Document, palette_commands, settings::Settings, ui};
use ct_model::annotation::{AudioVisualizerSource, SpectrumBandCount};
use ct_model::{Annotation, Clip, ClipId, ClipSource, Group, Project, Time};
use ui::annotations::commands::Command;

static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn fixture() -> (egui::Context, EditorApp, ClipId) {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let mut annotation = Annotation::audio_spectrum();
    annotation.audio_source = AudioVisualizerSource::TrackPreMaster(project.timeline.tracks[1].id);
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    app.state.selection = vec![id];
    (ctx, app, id)
}

fn bands(app: &EditorApp, id: ClipId) -> SpectrumBandCount {
    let ClipSource::Annotation(annotation) = &app.project().timeline.clip(id).unwrap().source
    else {
        panic!("spectrum");
    };
    annotation.spectrum_bands
}

#[test]
fn each_palette_choice_uses_one_undo_and_reselection_changes_no_history() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    let (ctx, mut app, id) = fixture();
    let baseline = app.root_project().clone();
    for (count, expected) in [
        (8, SpectrumBandCount::Eight),
        (16, SpectrumBandCount::Sixteen),
        (32, SpectrumBandCount::ThirtyTwo),
    ] {
        let matching: Vec<_> = palette_commands::all()
            .into_iter()
            .filter(|command| command.stable_id() == format!("annotation.spectrum_bands.{count}"))
            .collect();
        assert_eq!(matching.len(), 1);
        let command = matching[0];
        let before = app.root_project().clone();
        assert!(command.enabled(&app));
        command.execute(&mut app, &ctx);
        assert_eq!(bands(&app, id), expected);
        let changed = app.root_project().clone();
        let undo = app.doc.editor.undo_id();
        assert!(!command.enabled(&app));
        command.execute(&mut app, &ctx);
        assert_eq!(app.doc.editor.undo_id(), undo);
        assert!(app.doc.editor.undo());
        assert_eq!(app.root_project(), &before);
        assert!(app.doc.editor.redo());
        assert_eq!(app.root_project(), &changed);
    }
    assert_eq!(app.project().timeline, baseline.timeline);
    Command::SetSpectrumBands(SpectrumBandCount::Eight).execute(&mut app);
    Command::SaveFavorite.execute(&mut app);
    assert_eq!(
        app.settings.favorite_annotations[0].spectrum_bands,
        SpectrumBandCount::Eight
    );
    assert_eq!(
        app.settings.favorite_annotations[0].audio_source,
        AudioVisualizerSource::Unbound
    );
}

#[test]
fn unavailable_targets_cannot_change_project_even_through_direct_dispatch() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    for case in 0..4 {
        let (_, mut app, id) = fixture();
        match case {
            0 => app
                .doc
                .editor
                .apply_untracked(|project| project.timeline.tracks[0].locked = true),
            1 => app.state.selection.clear(),
            2 => app.state.selection = vec![id, id],
            _ => app.doc.editor.apply_untracked(|project| {
                project.timeline.tracks[0].clips[0].source =
                    ClipSource::Annotation(Box::new(Annotation::audio_waveform()))
            }),
        }
        let before = app.root_project().clone();
        let undo = app.doc.editor.undo_id();
        let command = Command::SetSpectrumBands(SpectrumBandCount::Eight);
        assert!(!command.enabled(&app));
        command.execute(&mut app);
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), undo);
    }
}

#[test]
fn opened_group_edits_local_spectrum_and_locked_ancestor_refuses() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    for locked in [false, true] {
        let (_, mut app, id) = fixture();
        let mut root = Project::default();
        let group = root
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(2.0),
                    ClipSource::Group(Box::new(Group::new(app.project().timeline.clone()))),
                    Time::ZERO,
                    Some(Time::from_seconds(2.0)),
                ),
            )
            .unwrap();
        root.timeline.tracks[0].locked = locked;
        app.doc = Document::new(root, None);
        ui::groups::open(&mut app, group);
        app.state.selection = vec![id];
        let before = app.root_project().clone();
        let command = Command::SetSpectrumBands(SpectrumBandCount::Sixteen);
        assert_eq!(command.enabled(&app), !locked);
        command.execute(&mut app);
        if locked {
            assert_eq!(app.root_project(), &before);
            assert!(!app.doc.editor.can_undo());
        } else {
            assert_eq!(bands(&app, id), SpectrumBandCount::Sixteen);
            assert!(app.doc.editor.undo());
            assert_eq!(app.root_project(), &before);
            assert!(!app.doc.editor.can_undo());
        }
    }
}
