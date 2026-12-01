//! G4 runtime baseline using only APIs available before command expansion.
//!
//! Copy to `crates/ct-app/tests/palette_properties_effects.rs` after the T4
//! checkpoint. These literal inventories are independent of the production enums.
//! The properties test drives the existing visible button without a GPU renderer.

use ct_app::{EditorApp, palette_commands, settings::Settings, ui};
use ct_i18n::Language;
use ct_model::{
    Animatable, Clip, ClipSource, Time,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
    motion::{CornerPin, MotionPath},
    transition::{Transition, TransitionKind},
    zoom::ZoomRest,
};
use egui_kittest::{Harness, kittest::Queryable};

static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn english() -> std::sync::MutexGuard<'static, ()> {
    let guard = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    ct_i18n::set_language(Language::English);
    guard
}

/// Require the operation and its subject in one label. A generic "Remove effect"
/// cannot stand in for all independently targeted effects.
fn assert_named_operations(operations: &[String]) {
    let labels: Vec<_> = palette_commands::all()
        .into_iter()
        .map(|command| command.label().to_lowercase())
        .collect();
    let missing: Vec<_> = operations
        .iter()
        .filter(|operation| {
            let words: Vec<_> = operation
                .split_whitespace()
                .map(str::to_lowercase)
                .collect();
            !labels.iter().any(|label| {
                words.iter().all(|word| {
                    label
                        .split(|character: char| !character.is_alphanumeric())
                        .any(|token| token == word)
                })
            })
        })
        .collect();
    assert!(
        missing.is_empty(),
        "Visible operations missing from the palette: {missing:?}"
    );
}

#[test]
fn property_reset_and_each_key_operation_are_named() {
    let _language = english();
    let mut operations = vec!["Reset properties".to_owned()];
    for property in ["position", "scale", "rotation", "opacity", "volume"] {
        for operation in ["Add", "Remove"] {
            operations.push(format!("{operation} {property} keyframe"));
        }
    }
    assert_named_operations(&operations);
}

#[test]
fn visual_effect_reset_and_remove_target_each_named_effect() {
    let _language = english();
    let mut operations = Vec::new();
    for effect in [
        "Chroma key",
        "Color adjustment",
        "LUT filter",
        "Mask",
        "Freeze region",
        "Rounded corners",
        "Border",
        "Drop shadow",
        "Glow",
        "Device frame",
    ] {
        for operation in ["Reset", "Remove"] {
            operations.push(format!("{operation} {effect}"));
        }
    }
    assert_named_operations(&operations);
}

#[test]
fn audio_effect_removal_is_named_for_each_existing_effect() {
    let _language = english();
    assert_named_operations(
        &[
            "Noise removal",
            "Leveling",
            "Normalize",
            "Compressor",
            "Limiter",
        ]
        .map(|effect| format!("Remove {effect}")),
    );
}

#[test]
fn effect_file_picker_and_freeze_region_operations_are_named() {
    let _language = english();
    assert_named_operations(&[
        "Choose LUT".into(),
        "Edit freeze region on canvas".into(),
        "Use frame at playhead".into(),
        "Finish editing freeze region".into(),
    ]);
}

#[test]
fn watermark_lifecycle_is_named_independently_of_project_properties() {
    let _language = english();
    assert_named_operations(&[
        "Add watermark".into(),
        "Choose watermark image".into(),
        "Remove watermark".into(),
    ]);
}

fn properties_harness() -> Harness<'static, Option<EditorApp>> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 1800.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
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
                            let duration = Time::from_seconds(4.0);
                            let mut clip = Clip::new(
                                Time::from_seconds(1.0),
                                duration,
                                ClipSource::Color([30, 120, 210, 255]),
                                Time::ZERO,
                                None,
                            );
                            clip.transform.position = Animatable::constant([42.0, -15.0]);
                            clip.transform.position.set_at(
                                Time::from_seconds(2.0),
                                [80.0, 20.0],
                                true,
                            );
                            clip.transform.scale = Animatable::constant(1.75);
                            clip.transform.rotation = Animatable::constant(17.0);
                            clip.transform.opacity = Animatable::constant(0.6);
                            clip.transform.crop = Animatable::constant([0.1, 0.05, 0.2, 0.0]);
                            clip.transform.zoom_rest = Some(ZoomRest {
                                scale: 0.8,
                                position: [4.0, 6.0],
                            });
                            clip.transform.behaviors = vec![
                                Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, duration),
                                Behavior::new(BehaviorKind::Shake, BehaviorPhase::During, duration),
                            ];
                            clip.transform.motion_path = Some(MotionPath::new(
                                vec![[0.0, 0.0], [140.0, 80.0], [-30.0, 90.0]],
                                duration,
                            ));
                            let mut corners = CornerPin::default();
                            corners.points[0].set_at(Time::from_seconds(2.0), [0.15, 0.1], true);
                            clip.transform.corner_pin = Some(corners);
                            clip.effects.shadow = Some(Default::default());
                            clip.audio.volume = Animatable::constant(0.3);
                            clip.audio.fade_in = Time::from_millis(250);
                            clip.audio.fade_out = Time::from_millis(500);
                            clip.audio.pitch = 3.0;
                            clip.transitions.start = Some(Transition {
                                kind: TransitionKind::Fade,
                                duration: Time::from_millis(300),
                                easing: None,
                            });
                            project.timeline.insert_clip(0, clip)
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

#[test]
fn visible_reset_preserves_behaviors_path_corners_and_unrelated_state_in_one_undo() {
    let _language = english();
    let mut harness = properties_harness();
    harness.run();
    let app = harness.state().as_ref().unwrap();
    let id = app.state.selection[0];
    let before = app.project().clone();
    let undo = app.doc.editor.undo_id();
    let mut expected = before.clone();
    let at = expected.timeline.find(id).unwrap();
    let clip = &mut expected.timeline.tracks[at.track].clips[at.index];
    // This is the independently documented reset boundary, not Transform::default.
    clip.transform.position = Animatable::constant([0.0, 0.0]);
    clip.transform.scale = Animatable::constant(1.0);
    clip.transform.rotation = Animatable::constant(0.0);
    clip.transform.opacity = Animatable::constant(1.0);
    clip.transform.crop = Animatable::constant([0.0; 4]);
    clip.transform.zoom_rest = None;
    clip.audio.volume = Animatable::constant(1.0);

    harness
        .get_by_label_contains("Reset properties")
        .scroll_to_me();
    harness.run();
    harness.get_by_label_contains("Reset properties").click();
    harness.run();
    let app = harness.state_mut().as_mut().unwrap();
    let after = app.project().timeline.clip(id).unwrap();
    let original = before.timeline.clip(id).unwrap();
    assert_eq!(
        after.transform.behaviors, original.transform.behaviors,
        "reset must preserve behaviors"
    );
    assert_eq!(
        after.transform.motion_path, original.transform.motion_path,
        "reset must preserve the motion path"
    );
    assert_eq!(
        after.transform.corner_pin, original.transform.corner_pin,
        "reset must preserve perspective keys"
    );
    assert_eq!(
        app.project(),
        &expected,
        "only the documented base properties reset"
    );
    assert_ne!(app.doc.editor.undo_id(), undo);
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(
        app.doc.editor.undo_id(),
        undo,
        "one click creates exactly one undo step"
    );
    assert!(app.doc.editor.redo());
    assert_eq!(app.project(), &expected);
}

#[test]
fn preexisting_effect_creation_is_a_positive_control() {
    let _language = english();
    assert_named_operations(&[
        "Visual effects Drop shadow".into(),
        "Audio effects Compressor".into(),
    ]);
}
