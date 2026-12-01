//! Spectrum styles through the palette: one Undo per choice, no history for a
//! repeated choice, favorites keep the style, and local/ancestor locks refuse.
use ct_app::{EditorApp, document::Document, palette_commands, settings::Settings, ui};
use ct_model::annotation::{AudioVisualizerSource, SpectrumInnerRadius, SpectrumStyle};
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

fn style(app: &EditorApp, id: ClipId) -> SpectrumStyle {
    let ClipSource::Annotation(annotation) = &app.project().timeline.clip(id).unwrap().source
    else {
        panic!("spectrum");
    };
    annotation.spectrum_style
}

fn palette(id: &str) -> palette_commands::Command {
    let matching: Vec<_> = palette_commands::all()
        .into_iter()
        .filter(|command| command.stable_id() == id)
        .collect();
    assert_eq!(matching.len(), 1, "{id}");
    matching[0]
}

/// Runs a palette command that must make exactly one Undo step, then checks Undo,
/// Redo and that running it again (now disabled) records nothing.
fn one_step(ctx: &egui::Context, app: &mut EditorApp, id: &str) -> Project {
    let command = palette(id);
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(command.enabled(app), "{id}");
    command.execute(app, ctx);
    let changed = app.root_project().clone();
    assert_ne!(&changed, &before, "{id}");
    let step = app.doc.editor.undo_id();
    assert_ne!(step, undo);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before, "{id}: one Undo restores");
    assert_eq!(app.doc.editor.undo_id(), undo, "{id}: exactly one step");
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &changed);
    changed
}

#[test]
fn each_palette_choice_uses_one_undo_and_repeated_choices_change_no_history() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    let (ctx, mut app, id) = fixture();
    let baseline = app.root_project().clone();
    // Bars is current: only the other styles are offered.
    assert!(!palette("annotation.spectrum_style.bars").enabled(&app));
    for radius in SpectrumInnerRadius::ALL {
        let id = format!("annotation.spectrum_inner_radius.{}", radius.percent());
        assert!(!palette(&id).enabled(&app), "no radius for bars");
    }
    assert!(!palette("annotation.spectrum_line_fill").enabled(&app));

    one_step(&ctx, &mut app, "annotation.spectrum_style.radial");
    assert_eq!(style(&app, id), SpectrumStyle::RADIAL);
    // Choosing Radial again is not offered and records nothing.
    let undo = app.doc.editor.undo_id();
    let radial = palette("annotation.spectrum_style.radial");
    assert!(!radial.enabled(&app));
    radial.execute(&mut app, &ctx);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(!palette("annotation.spectrum_line_fill").enabled(&app));
    assert!(!palette("annotation.spectrum_inner_radius.50").enabled(&app));
    for radius in [
        SpectrumInnerRadius::Zero,
        SpectrumInnerRadius::ThreeQuarters,
        SpectrumInnerRadius::Quarter,
    ] {
        one_step(
            &ctx,
            &mut app,
            &format!("annotation.spectrum_inner_radius.{}", radius.percent()),
        );
        assert_eq!(
            style(&app, id),
            SpectrumStyle::Radial {
                inner_radius: radius
            }
        );
    }

    one_step(&ctx, &mut app, "annotation.spectrum_style.line");
    assert_eq!(style(&app, id), SpectrumStyle::Line { fill: true });
    one_step(&ctx, &mut app, "annotation.spectrum_line_fill");
    assert_eq!(style(&app, id), SpectrumStyle::Line { fill: false });
    one_step(&ctx, &mut app, "annotation.spectrum_line_fill");
    assert_eq!(style(&app, id), SpectrumStyle::Line { fill: true });

    one_step(&ctx, &mut app, "annotation.spectrum_style.bars");
    assert_eq!(style(&app, id), SpectrumStyle::Bars);
    assert_eq!(app.project().timeline, baseline.timeline);

    // A saved favorite keeps the style (and drops the local source binding).
    Command::SetSpectrumStyle(SpectrumStyle::RADIAL).execute(&mut app);
    Command::SetSpectrumInnerRadius(SpectrumInnerRadius::Quarter).execute(&mut app);
    Command::SaveFavorite.execute(&mut app);
    let favorite = &app.settings.favorite_annotations[0];
    assert_eq!(
        favorite.spectrum_style,
        SpectrumStyle::Radial {
            inner_radius: SpectrumInnerRadius::Quarter
        }
    );
    assert_eq!(favorite.audio_source, AudioVisualizerSource::Unbound);
}

#[test]
fn style_commands_change_only_the_style_and_keep_audio_inputs() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    let (_, mut app, id) = fixture();
    Command::SetSpectrumBands(ct_model::annotation::SpectrumBandCount::Sixteen).execute(&mut app);
    let before = match &app.project().timeline.clip(id).unwrap().source {
        ClipSource::Annotation(annotation) => annotation.as_ref().clone(),
        _ => panic!("spectrum"),
    };
    Command::SetSpectrumStyle(SpectrumStyle::LINE).execute(&mut app);
    let ClipSource::Annotation(after) = &app.project().timeline.clip(id).unwrap().source else {
        panic!("spectrum");
    };
    let mut expected = before;
    expected.spectrum_style = SpectrumStyle::LINE;
    assert_eq!(
        after.as_ref(),
        &expected,
        "source, bands, color and size stay"
    );
}

#[test]
fn unavailable_targets_cannot_change_the_project_even_through_direct_dispatch() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    for case in 0..5 {
        let (_, mut app, id) = fixture();
        match case {
            0 => app
                .doc
                .editor
                .apply_untracked(|project| project.timeline.tracks[0].locked = true),
            1 => app.state.selection.clear(),
            2 => app.state.selection = vec![id, id],
            3 => app.doc.editor.apply_untracked(|project| {
                project.timeline.tracks[0].clips[0].source =
                    ClipSource::Annotation(Box::new(Annotation::audio_waveform()))
            }),
            _ => app.doc.editor.apply_untracked(|project| {
                project.timeline.tracks[0].clips[0].source =
                    ClipSource::Annotation(Box::new(Annotation::audio_level_bars()))
            }),
        }
        let before = app.root_project().clone();
        let undo = app.doc.editor.undo_id();
        for command in [
            Command::SetSpectrumStyle(SpectrumStyle::RADIAL),
            Command::SetSpectrumStyle(SpectrumStyle::LINE),
            Command::SetSpectrumInnerRadius(SpectrumInnerRadius::Zero),
            Command::ToggleSpectrumLineFill,
        ] {
            assert!(!command.enabled(&app), "case {case}: {command:?}");
            command.execute(&mut app);
            assert_eq!(app.root_project(), &before);
            assert_eq!(app.doc.editor.undo_id(), undo);
        }
    }
    // Options of another style are refused instead of switching the style.
    let (_, mut app, id) = fixture();
    Command::SetSpectrumStyle(SpectrumStyle::LINE).execute(&mut app);
    let undo = app.doc.editor.undo_id();
    Command::SetSpectrumInnerRadius(SpectrumInnerRadius::Zero).execute(&mut app);
    assert_eq!(style(&app, id), SpectrumStyle::LINE);
    assert_eq!(app.doc.editor.undo_id(), undo);
    Command::SetSpectrumStyle(SpectrumStyle::RADIAL).execute(&mut app);
    let undo = app.doc.editor.undo_id();
    Command::ToggleSpectrumLineFill.execute(&mut app);
    assert_eq!(style(&app, id), SpectrumStyle::RADIAL);
    assert_eq!(app.doc.editor.undo_id(), undo);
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
        let command = Command::SetSpectrumStyle(SpectrumStyle::RADIAL);
        assert_eq!(command.enabled(&app), !locked);
        command.execute(&mut app);
        if locked {
            assert_eq!(app.root_project(), &before);
            assert!(!app.doc.editor.can_undo());
        } else {
            assert_eq!(style(&app, id), SpectrumStyle::RADIAL);
            assert_eq!(app.root_project().required_version(), 48);
            assert!(app.doc.editor.undo());
            assert_eq!(app.root_project(), &before);
            assert!(!app.doc.editor.can_undo());
        }
    }
}
