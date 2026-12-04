//! Independent visible-control versus palette dispatch and target validation.
use ct_app::{EditorApp, palette_commands, settings::Settings, ui};
use ct_i18n::Language;
use ct_model::{Clip, ClipId, ClipSource, MediaId, Time};
use egui_kittest::{Harness, kittest::Queryable};

#[path = "palette_effect_lifecycle/controls.rs"]
mod controls;
#[path = "palette_effect_lifecycle/files.rs"]
mod files;
#[path = "palette_effect_lifecycle/freeze_mode.rs"]
mod freeze_mode;
#[path = "palette_effect_lifecycle/targets.rs"]
mod targets;
static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn english() -> std::sync::MutexGuard<'static, ()> {
    let lock = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    ct_i18n::set_language(Language::English);
    lock
}
fn app_fixture(clip: Clip) -> (egui::Context, EditorApp, ClipId) {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let id = app
        .edit("Fixture", |project| project.timeline.insert_clip(0, clip))
        .unwrap();
    app.state.selection = vec![id];
    app.state.playhead = Time::from_seconds(2.0);
    (ctx, app, id)
}
fn clip(audio: bool) -> Clip {
    Clip::new(
        Time::from_seconds(1.0),
        Time::from_seconds(4.0),
        ClipSource::Media {
            media: MediaId(99),
            video_stream: (!audio).then_some(0),
            audio_stream: audio.then_some(1),
        },
        Time::from_seconds(0.5),
        Some(Time::from_seconds(8.0)),
    )
}
fn harness(clip: Clip) -> Harness<'static, Option<EditorApp>> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 1800.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new(
                        ui.ctx(),
                        Settings {
                            language: Some(Language::English),
                            ..Settings::default()
                        },
                        None,
                        None,
                    );
                    let id = app
                        .edit("Fixture", |project| {
                            project.timeline.insert_clip(0, clip.clone())
                        })
                        .unwrap();
                    app.state.selection = vec![id];
                    app.state.playhead = Time::from_seconds(2.0);
                    app
                });
                ui::properties::show(ui, app);
            },
            None,
        )
}
fn run_palette(app: &mut EditorApp, ctx: &egui::Context, label: &str) {
    let matching: Vec<_> = palette_commands::all()
        .into_iter()
        .filter(|command| command.label() == label)
        .collect();
    assert_eq!(matching.len(), 1, "one unambiguous command for {label}");
    assert!(matching[0].enabled(app));
    matching[0].execute(app, ctx);
}

#[test]
fn each_visual_effect_reset_and_remove_matches_its_visible_button_and_one_undo() {
    let _language = english();
    use ui::visual_fx::{FxKind, commands::Command};
    // This list intentionally does not come from the registry under test.
    for kind in [
        FxKind::ChromaKey,
        FxKind::BackgroundRemoval,
        FxKind::Color,
        FxKind::Lut,
        FxKind::Mask,
        FxKind::FreezeRegion,
        FxKind::Corners,
        FxKind::Border,
        FxKind::Shadow,
        FxKind::Glow,
        FxKind::DeviceFrame,
        FxKind::MotionBlur,
    ] {
        for command in [Command::Reset(kind), Command::Remove(kind)] {
            let mut source = clip(false);
            kind.reset(&mut source.effects);
            match kind {
                FxKind::ChromaKey => {
                    source.effects.chroma_key.as_mut().unwrap().color = [30, 40, 90]
                }
                FxKind::BackgroundRemoval => {
                    source.effects.background_removal.as_mut().unwrap().edge = 0.3
                }
                FxKind::Color => source.effects.color.as_mut().unwrap().brightness = 0.3,
                FxKind::Lut => {
                    source.effects.lut = Some(ct_model::effects::LutFilter {
                        path: "missing.cube".into(),
                        strength: 0.3,
                    })
                }
                FxKind::Mask => source.effects.mask.as_mut().unwrap().invert = true,
                FxKind::FreezeRegion => {
                    source.effects.freeze.as_mut().unwrap().rect = [0.1, 0.1, 0.7, 0.7]
                }
                FxKind::Corners => source.effects.corners.as_mut().unwrap().radius = 17.0,
                FxKind::Border => source.effects.border.as_mut().unwrap().width = 17.0,
                FxKind::Shadow => source.effects.shadow.as_mut().unwrap().color[3] = 73,
                FxKind::Glow => source.effects.glow.as_mut().unwrap().intensity = 0.3,
                FxKind::DeviceFrame => source.effects.device_frame.as_mut().unwrap().light = true,
                FxKind::MotionBlur => {
                    source.effects.motion_blur.as_mut().unwrap().exposure = Time::from_millis(37);
                }
            }
            let (ctx, mut direct, _) = app_fixture(source.clone());
            let before = direct.project().clone();
            run_palette(&mut direct, &ctx, &command.label());
            let expected = direct.project().clone();
            assert_ne!(expected, before, "fixture changes for {command:?}");
            let mut ui = harness(source);
            ui.run();
            let undo = ui.state().as_ref().unwrap().doc.editor.undo_id();
            ui.get_by_label(&command.label()).scroll_to_me();
            ui.run();
            ui.get_by_label(&command.label()).click();
            ui.run();
            let app = ui.state_mut().as_mut().unwrap();
            assert_eq!(
                app.project(),
                &expected,
                "visible control equals palette: {command:?}"
            );
            assert!(app.doc.editor.undo());
            assert_eq!(app.project(), &before);
            assert_eq!(app.doc.editor.undo_id(), undo);
        }
    }
}

#[test]
fn audio_removal_and_property_key_buttons_match_palette() {
    let _language = english();
    use ui::audio_fx::commands::{Command as Audio, Effect};
    for effect in [
        Effect::NoiseRemoval,
        Effect::Equalizer,
        Effect::Leveling,
        Effect::Normalize,
        Effect::Compressor,
        Effect::Limiter,
    ] {
        let mut source = clip(true);
        source.audio.effects = ct_model::audio::AudioEffects {
            noise_removal: Some(Default::default()),
            equalizer: Some(Default::default()),
            leveling: Some(Default::default()),
            normalize: Some(Default::default()),
            compressor: Some(Default::default()),
            limiter: Some(Default::default()),
        };
        let command = Audio::Remove(effect);
        let (ctx, mut direct, _) = app_fixture(source.clone());
        let before = direct.project().clone();
        run_palette(&mut direct, &ctx, &command.label());
        let mut ui = harness(source);
        ui.run();
        let undo = ui.state().as_ref().unwrap().doc.editor.undo_id();
        ui.get_by_label(&command.label()).scroll_to_me();
        ui.run();
        ui.get_by_label(&command.label()).click();
        ui.run();
        let app = ui.state_mut().as_mut().unwrap();
        assert_eq!(app.project(), direct.project());
        assert!(app.doc.editor.undo());
        assert_eq!(app.project(), &before);
        assert_eq!(app.doc.editor.undo_id(), undo);
    }
    use ui::properties::commands::{Command, Property};
    for property in [
        Property::Position,
        Property::Scale,
        Property::Rotation,
        Property::Opacity,
        Property::Volume,
    ] {
        for add in [true, false] {
            let mut source = clip(property == Property::Volume);
            if !add {
                let at = Time::from_seconds(1.0);
                match property {
                    Property::Position => source.transform.position.add_keyframe(at),
                    Property::Scale => source.transform.scale.add_keyframe(at),
                    Property::Rotation => source.transform.rotation.add_keyframe(at),
                    Property::Opacity => source.transform.opacity.add_keyframe(at),
                    Property::Volume => source.audio.volume.add_keyframe(at),
                }
            }
            let command = if add {
                Command::AddKey(property)
            } else {
                Command::RemoveKey(property)
            };
            let label = if property == Property::Position {
                format!("{} (X)", command.label())
            } else {
                command.label()
            };
            let (ctx, mut direct, _) = app_fixture(source.clone());
            let before = direct.project().clone();
            run_palette(&mut direct, &ctx, &command.label());
            let mut ui = harness(source);
            ui.run();
            let undo = ui.state().as_ref().unwrap().doc.editor.undo_id();
            ui.get_by_label(&label).click();
            ui.run();
            let app = ui.state_mut().as_mut().unwrap();
            assert_eq!(app.project(), direct.project(), "{command:?}");
            assert!(app.doc.editor.undo());
            assert_eq!(app.project(), &before);
            assert_eq!(app.doc.editor.undo_id(), undo);
        }
    }
}
