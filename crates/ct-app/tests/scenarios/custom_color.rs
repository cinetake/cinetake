//! Actual custom-color review, shared renderer, and one-edit persistence.
use super::*;
use ct_model::Time;
use egui::accesskit::Role;

#[path = "custom_color/audio.rs"]
mod audio;
#[path = "custom_color/cursor.rs"]
mod cursor;
#[path = "custom_color/document_cache.rs"]
mod document_cache;
#[path = "custom_color/matte.rs"]
mod matte;

fn click(h: &mut Harness<'static, Option<EditorApp>>, role: Role, key: &str) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(role, &label).scroll_to_me();
    h.run_idle();
    let node = h.get_by_role_and_label(role, &label);
    assert!(!node.accesskit_node().is_disabled(), "enabled {key}");
    node.click();
    h.run_idle();
}

pub fn flow() {
    let owned = crate::failure_artifacts::FailureArtifacts::new("ct-custom-color-");
    let image = owned.path().join("owned.png");
    image::RgbaImage::from_pixel(160, 90, image::Rgba([230, 40, 60, 255]))
        .save(&image)
        .unwrap();
    let package = owned.path().join("invert.ctfx");
    std::fs::write(
        &package,
        br#"{"version":1,"profile":"clip-color-v1","name":"Invert mix","author":"Generated test fixture","license":"CC0-1.0","expression":"mix(rgb, vec3f(1.0) - rgb, vec3f(p.x))","parameters":[{"id":"strength","label":"Strength","min":0,"default":1,"max":1}],"required_capabilities":["clip-color"]}"#,
    )
    .unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    h.run_idle();
    app(&mut h)
        .edit("Generated small canvas", |project| {
            project.settings.canvas = [160, 90];
            Ok(())
        })
        .unwrap();
    app(&mut h).import_files(vec![image]);
    run_until(&mut h, |a| !a.project().media.is_empty());
    let media = app(&mut h).project().media[0].id;
    let id = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    let time = Time::from_seconds(1.0);
    app(&mut h).state.playhead = time;
    run_until(&mut h, |a| {
        a.player.position() == time && a.player.frame(id).is_some()
    });
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    click(&mut h, Role::Button, "custom-color-title");
    ct_app::custom_color::submit_package(app(&mut h), &package);
    h.run_idle();
    click(&mut h, Role::Button, "custom-color-preview");
    let preview = h
        .get_by_role_and_label(Role::Image, &ct_i18n::tr("custom-color-preview"))
        .rect();
    let capture = h.render().unwrap();
    let center = preview.center();
    assert_eq!(
        capture.get_pixel(center.x as u32, center.y as u32).0,
        [25, 215, 195, 255]
    );
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    click(&mut h, Role::Button, "prefs-apply");
    let applied = app(&mut h).root_project().clone();
    assert_eq!(
        applied
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .custom_color
            .as_ref()
            .unwrap()
            .values,
        [1.0]
    );
    let pixel = (45 * 160 + 80) * 4;
    let frame = ct_engine::export::render_frame(&applied, time, [160, 90], None).unwrap();
    assert_eq!(frame[pixel..pixel + 4], [25, 215, 195, 255]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &applied);
    let path = owned.path().join("inline-effect.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    std::fs::remove_file(&package).unwrap();
    let reopened = ct_model::Project::load(&path).unwrap();
    assert_eq!(reopened, applied);
    click(&mut h, Role::Button, "custom-color-title");
    click(&mut h, Role::CheckBox, "custom-color-enabled");
    click(&mut h, Role::Button, "prefs-apply");
    let disabled = app(&mut h).root_project().clone();
    assert!(
        !disabled
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .custom_color
            .as_ref()
            .unwrap()
            .enabled
    );
    let frame = ct_engine::export::render_frame(&disabled, time, [160, 90], None).unwrap();
    assert_eq!(frame[pixel..pixel + 4], [230, 40, 60, 255]);
    let mut rejected = applied;
    let at = rejected.timeline.find(id).unwrap();
    rejected.timeline.tracks[at.track].clips[at.index]
        .effects
        .custom_color
        .as_mut()
        .unwrap()
        .package
        .expression = "vec3f(10.0)".into();
    assert!(ct_engine::export::render_frame(&rejected, time, [160, 90], None).is_err());
}
