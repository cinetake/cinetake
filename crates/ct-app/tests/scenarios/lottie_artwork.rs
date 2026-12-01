//! Explicit generated Lottie import, real paint control, history and embedded persistence.
use super::*;
use ct_model::ClipSource;
use egui::accesskit::Role;

#[path = "lottie_artwork/static_dashes.rs"]
mod static_dashes;

#[path = "lottie_artwork/static_polystars.rs"]
mod static_polystars;

#[path = "lottie_artwork/paint_opacity.rs"]
mod paint_opacity;

#[path = "lottie_artwork/group_motion.rs"]
mod group_motion;

#[path = "lottie_artwork/animated_group_opacity.rs"]
mod animated_group_opacity;

#[path = "lottie_artwork/combined_group.rs"]
mod combined_group;

fn settle(h: &mut Harness<'static, Option<EditorApp>>) {
    h.run_steps(3);
    h.run_idle();
}

fn artwork(
    h: &mut Harness<'static, Option<EditorApp>>,
    id: ct_model::ClipId,
) -> ct_model::lottie::LottieArtwork {
    let ClipSource::Lottie(artwork) = &app(h).project().timeline.clip(id).unwrap().source else {
        panic!("expected embedded Lottie");
    };
    artwork.as_ref().clone()
}

pub fn flow() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("owned-animation.json");
    let json = br#"{"v":"5.12.2","fr":10,"ip":0,"op":20,"w":64,"h":48,"assets":[],"layers":[{"ty":4,"ip":0,"op":20,"st":0,"sr":1,"ddd":0,"ks":{"p":{"a":1,"k":[{"t":0,"s":[0,0,0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[12,0,0]}]},"a":{"a":0,"k":[0,0,0]},"s":{"a":0,"k":[100,100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}},"shapes":[{"ty":"rc","p":{"a":0,"k":[16,16]},"s":{"a":0,"k":[16,16]},"r":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100},"r":1}]}]}"#;
    std::fs::write(&source, json).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    let before = app(&mut h).root_project().clone();
    let id = ct_app::lottie_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    let original = artwork(&mut h, id);
    assert_eq!(original.name, "owned-animation");
    assert_eq!(original.layers.len(), 1);
    assert_eq!(original.layers[0].shapes.len(), 1);
    assert_eq!(original.duration(), ct_model::Time::from_seconds(2.0));
    let clip = app(&mut h).project().timeline.clip(id).unwrap();
    assert_eq!(clip.duration, ct_model::Time::from_seconds(2.0));
    assert_eq!(clip.source_len, Some(ct_model::Time::from_seconds(2.0)));
    assert_eq!(clip.source_in, ct_model::Time::ZERO);
    let undo = app(&mut h).doc.editor.undo_id();
    assert!(undo.is_some());
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);

    let label = ct_i18n::tr!("lottie-paint-fill", layer = 1_i64, number = 1_i64);
    h.get_by_role_and_label(Role::ColorWell, &label)
        .scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "opening the picker is a true no-op"
    );

    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    // The existing egui byte-color editor exposes prefixed R/G/B/A values.
    h.query_all_by_role(Role::SpinButton)
        .find(|node| {
            node.accesskit_node()
                .value()
                .is_some_and(|value| value.starts_with("R "))
        })
        .expect("red channel in the real color popup")
        .click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("200".into()));
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    app(&mut h).finish_live_edit();
    let mut expected = original.clone();
    expected.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 0, 0, 255]);
    assert_eq!(
        artwork(&mut h, id),
        expected,
        "only the selected fill changes; geometry and animation keys remain exact"
    );
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(
        app(&mut h).root_project(),
        &imported,
        "one color gesture is one Undo"
    );
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(std::fs::read(&source).unwrap(), json);

    let path = directory.path().join("embedded.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    std::fs::remove_file(&source).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(
        reopened.root_project(),
        &edited,
        "embedded geometry survives removal of the original file"
    );
    app(&mut h).doc = reopened;
    app(&mut h).set_selection(vec![id]);
    app(&mut h)
        .edit("Lock Lottie track", |project| {
            let at = project.timeline.find(id).unwrap();
            project.timeline.tracks[at.track].locked = true;
            Ok(())
        })
        .unwrap();
    settle(&mut h);
    assert!(
        h.get_by_role_and_label(Role::ColorWell, &label)
            .accesskit_node()
            .is_disabled()
    );
    let unsupported = directory.path().join("unsupported.json");
    std::fs::write(&unsupported, br#"{"v":"5.12.2","fr":10,"ip":0,"op":20,"w":64,"h":48,"assets":[{"id":"external","p":"file:///unapproved.png"}],"layers":[]}"#).unwrap();
    let protected = app(&mut h).root_project().clone();
    let protected_history = app(&mut h).doc.editor.undo_id();
    assert!(ct_app::lottie_artwork::import_file(app(&mut h), &unsupported).is_none());
    assert_eq!(app(&mut h).root_project(), &protected);
    assert_eq!(app(&mut h).doc.editor.undo_id(), protected_history);
    assert!(
        app(&mut h)
            .state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error)
    );
    drop(h);
    directory.close().unwrap();
}

#[test]
fn lottie_layer_opacity_import_canvas_history_and_embedded_save_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("authored-layer-fade.json");
    let geometry = |position, color| {
        serde_json::json!({"ty":"gr","it":[
            {"ty":"rc","p":{"a":0,"k":position},"s":{"a":0,"k":[16,16]},"r":{"a":0,"k":0}},
            {"ty":"fl","c":{"a":0,"k":color},"o":{"a":0,"k":100},"r":1}
        ]})
    };
    // Lottie groups are authored front-to-back: blue covers red in the overlap.
    let json = serde_json::json!({"v":"5.12.2","fr":10,"ip":0,"op":20,"w":32,"h":24,"assets":[],"layers":[{
        "ty":4,"ip":0,"op":20,"st":0,"sr":1,"ks":{
            "o":{"a":1,"k":[{"t":0,"s":[0],"e":[100],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[100]}]}
        },"shapes":[geometry([18,12], [0,0,1,1]),geometry([10,12], [1,0,0,1])]
    }]}).to_string();
    std::fs::write(&source, &json).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    settle(&mut h);
    app(&mut h)
        .edit("Set generated layer opacity canvas", |project| {
            project.settings.canvas = [32, 24];
            project.settings.background = [0, 0, 0, 255];
            project.settings.frame_rate = ct_model::FrameRate::FPS_30;
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::lottie_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert_eq!(artwork(&mut h, id).layers[0].shapes.len(), 2);
    let imported = app(&mut h).root_project().clone();
    assert_eq!(imported.required_version(), 24);
    assert_eq!(
        imported.timeline.clip(id).unwrap().duration,
        ct_model::Time::from_seconds(2.0)
    );
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h).state.selection.clear();

    for (at, channel) in [
        (ct_model::Time::ZERO, 0),
        (ct_model::Time::from_millis(500), 128),
        (ct_model::FrameRate::FPS_30.time_of_frame(17), 128),
        (ct_model::Time::from_millis(1000), 255),
        (ct_model::Time::from_millis(500), 128),
    ] {
        app(&mut h).state.playhead = at;
        settle(&mut h);
        let frame = ct_engine::export::render_frame(app(&mut h).root_project(), at, [32, 24], None)
            .unwrap();
        let rect = app(&mut h).state.canvas.last_view;
        assert!(rect.width() > 64.0 && rect.height() > 48.0);
        let canvas = h.render().unwrap();
        for (x, expected) in [
            (6, [channel, 0, 0, 255]),
            (14, [0, 0, channel, 255]),
            (22, [0, 0, channel, 255]),
        ] {
            let p = (12 * 32 + x) * 4;
            assert!(
                frame[p..p + 4]
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 1),
                "frame at {at:?}, x={x}"
            );
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * x as f32 / 32.0) as u32,
                    (rect.top() + rect.height() * 0.5) as u32,
                )
                .0;
            assert!(
                shown
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 2),
                "canvas at {at:?}, x={x}: {shown:?}"
            );
        }
    }
    assert_eq!(app(&mut h).root_project(), &imported);
    assert_eq!(std::fs::read(&source).unwrap(), json.as_bytes());
    let path = directory.path().join("embedded-layer-opacity.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        24
    );
    std::fs::remove_file(&source).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), &imported);
    let frame = ct_engine::export::render_frame(
        reopened.root_project(),
        ct_model::Time::from_millis(500),
        [32, 24],
        None,
    )
    .unwrap();
    let at = (12 * 32 + 14) * 4;
    assert!(
        frame[at..at + 4]
            .iter()
            .zip([0, 0, 128, 255])
            .all(|(a, b)| a.abs_diff(b) <= 1)
    );
}
#[test]
fn lottie_animated_paints_import_override_reset_history_and_embedded_frames_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("authored-solid-color-keys.json");
    let json = serde_json::json!({"v":"5.12.2","fr":10,"ip":0,"op":20,"w":32,"h":24,"assets":[],"layers":[{
        "ty":4,"ip":0,"op":20,"ks":{},"shapes":[
            {"ty":"rc","p":{"a":0,"k":[16,12]},"s":{"a":0,"k":[16,16]},"r":{"a":0,"k":0}},
            {"ty":"st","c":{"a":1,"k":[{"t":0,"s":[0,0,1,1],"h":1},{"t":10,"s":[1,1,0,1]}]},"o":{"a":0,"k":100},"w":{"a":0,"k":4}},
            {"ty":"fl","c":{"a":1,"k":[{"t":0,"s":[1,0,0],"e":[0,1,0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[0,1,0]}]},"o":{"a":0,"k":100}}
        ]
    }]}).to_string();
    std::fs::write(&source, &json).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated animated paint canvas", |project| {
            project.settings.canvas = [32, 24];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::lottie_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let imported = app(&mut h).root_project().clone();
    let original = artwork(&mut h, id);
    assert_eq!(original.layers[0].paint_tracks.len(), 2);
    assert_eq!(imported.required_version(), 27);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);

    fn check(
        h: &mut Harness<'static, Option<EditorApp>>,
        at: ct_model::Time,
        fill: [u8; 4],
        stroke: [u8; 4],
    ) {
        let history = app(h).doc.editor.undo_id();
        app(h).set_selection(Vec::new());
        app(h).state.playhead = at;
        settle(h);
        let frame =
            ct_engine::export::render_frame(app(h).root_project(), at, [32, 24], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        for (x, expected) in [(16, fill), (8, stroke)] {
            let offset = (12 * 32 + x) * 4;
            assert_eq!(
                &frame[offset..offset + 4],
                &expected,
                "literal frame at {at:?}, x={x}"
            );
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * x as f32 / 32.0) as u32,
                    (rect.top() + rect.height() * 0.5) as u32,
                )
                .0;
            assert!(
                shown
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 2),
                "canvas at {at:?}, x={x}: {shown:?}"
            );
        }
        assert_eq!(app(h).doc.editor.undo_id(), history);
    }
    for (millis, fill, stroke) in [
        (0, [255, 0, 0, 255], [0, 0, 255, 255]),
        (500, [128, 128, 0, 255], [0, 0, 255, 255]),
        (1000, [0, 255, 0, 255], [255, 255, 0, 255]),
    ] {
        check(&mut h, ct_model::Time::from_millis(millis), fill, stroke);
    }
    assert_eq!(app(&mut h).root_project(), &imported);
    // The fixture sets ordinary saved trim/speed fields; the actual interactive
    // route below is import, paint popup, Reset, Undo/Redo and embedded reopen.
    app(&mut h)
        .edit("Generated trimmed double-speed paint clip", |project| {
            let at = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            clip.source_in = ct_model::Time::from_millis(400);
            clip.duration = ct_model::Time::from_millis(600);
            clip.speed = ct_model::Speed::from_factor(2.0);
            Ok(())
        })
        .unwrap();
    check(
        &mut h,
        ct_model::Time::from_millis(100),
        [102, 153, 0, 255],
        [0, 0, 255, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        [0, 255, 0, 255],
        [255, 255, 0, 255],
    );
    let animated = app(&mut h).root_project().clone();
    assert_eq!(artwork(&mut h, id), original);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let label = ct_i18n::tr!("lottie-paint-fill", layer = 1_i64, number = 1_i64);
    h.get_by_role_and_label(Role::ColorWell, &label)
        .scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    h.query_all_by_role(Role::SpinButton)
        .find(|node| {
            node.accesskit_node()
                .value()
                .is_some_and(|value| value.starts_with("R "))
        })
        .expect("red channel in real paint popup")
        .click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("200".into()));
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    app(&mut h).finish_live_edit();
    let mut expected = original.clone();
    expected.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 0, 0, 255]);
    assert_eq!(artwork(&mut h, id), expected);
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &animated);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    check(
        &mut h,
        ct_model::Time::from_millis(100),
        [200, 0, 0, 255],
        [0, 0, 255, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        [200, 0, 0, 255],
        [255, 255, 0, 255],
    );
    assert_eq!(std::fs::read(&source).unwrap(), json.as_bytes());
    let path = directory.path().join("embedded-paint-animation.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        27
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    check(
        &mut h,
        ct_model::Time::from_millis(100),
        [102, 153, 0, 255],
        [0, 0, 255, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        [0, 255, 0, 255],
        [255, 255, 0, 255],
    );
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    app(&mut h).doc.save_as(&path).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), app(&mut h).root_project());
    assert_eq!(reopened.root_project().required_version(), 27);
    if let Some(output) = std::env::var_os("CT_LOTTIE_PAINT_FIXTURE") {
        // Root may retain these generated, self-contained projects for ordinary
        // CLI acceptance. Never overwrite a prior fixture or publish elsewhere.
        let output = std::path::PathBuf::from(output);
        let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .canonicalize()
            .unwrap();
        assert_eq!(output.parent().unwrap().canonicalize().unwrap(), target);
        std::fs::create_dir(&output).unwrap();
        imported.save(&output.join("whole.ctproj")).unwrap();
        reopened
            .root_project()
            .save(&output.join("trimmed.ctproj"))
            .unwrap();
    }
}
#[test]
fn lottie_static_group_opacity_import_overlap_colors_history_and_embedded_frames_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("static-group-overlap.json");
    let leaf = |x, color| {
        serde_json::json!({"ty":"gr","it":[
            {"ty":"rc","p":{"a":0,"k":[x,8]},"s":{"a":0,"k":[12,12]},"r":{"a":0,"k":0}},
            {"ty":"fl","c":color,"o":{"a":0,"k":100}}
        ]})
    };
    let blue = serde_json::json!({"a":1,"k":[{"t":0,"s":[0,0,1],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[0,1,0]}]});
    let json=serde_json::json!({"v":"5.12.2","fr":10,"ip":0,"op":20,"w":32,"h":16,"assets":[],"layers":[{
        "ty":4,"ip":0,"op":20,"ks":{"o":{"a":0,"k":50}},"shapes":[{"ty":"gr","it":[leaf(18,blue),leaf(10,serde_json::json!({"a":0,"k":[1,0,0,1]})),{"ty":"tr","o":{"a":0,"k":50}}]}]
    }]}).to_string();
    std::fs::write(&source, &json).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated group-opacity canvas", |project| {
            project.settings.canvas = [32, 16];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::lottie_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let imported = app(&mut h).root_project().clone();
    let original = artwork(&mut h, id);
    assert_eq!(imported.required_version(), 28);
    assert_eq!(
        original.layers[0].opacity_groups,
        vec![ct_model::lottie::LottieOpacityGroup {
            first_shape: 0,
            end_shape: 2,
            opacity: 50.0,
            opacity_track: None,
        }]
    );
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    fn check(h: &mut Harness<'static, Option<EditorApp>>, at: ct_model::Time, front: [u8; 4]) {
        let history = app(h).doc.editor.undo_id();
        app(h).set_selection(Vec::new());
        app(h).state.playhead = at;
        settle(h);
        let frame =
            ct_engine::export::render_frame(app(h).root_project(), at, [32, 16], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        for (x, expected) in [(6, [64, 0, 0, 255]), (14, front), (22, front)] {
            let offset = (8 * 32 + x) * 4;
            assert!(
                frame[offset..offset + 4]
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 1),
                "literal group/frame pixel at {at:?},x={x}: {:?}",
                &frame[offset..offset + 4]
            );
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * x as f32 / 32.0) as u32,
                    (rect.top() + rect.height() * 0.5) as u32,
                )
                .0;
            assert!(
                shown
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 2),
                "canvas at{at:?},x={x}: {shown:?}"
            );
        }
        assert_eq!(app(h).doc.editor.undo_id(), history);
    }
    check(&mut h, ct_model::Time::ZERO, [0, 0, 64, 255]);
    check(&mut h, ct_model::Time::from_millis(500), [0, 32, 32, 255]);
    assert_eq!(app(&mut h).root_project(), &imported);
    // Generated trim/speed data exercises the ordinary saved source clock. The
    // actual pointer route is paint override/Reset, with import/history/reopen.
    app(&mut h)
        .edit("Generated trimmed double-speed group", |project| {
            let at = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            clip.source_in = ct_model::Time::from_millis(400);
            clip.duration = ct_model::Time::from_millis(600);
            clip.speed = ct_model::Speed::from_factor(2.0);
            Ok(())
        })
        .unwrap();
    check(&mut h, ct_model::Time::from_millis(50), [0, 32, 32, 255]);
    check(&mut h, ct_model::Time::from_millis(300), [0, 64, 0, 255]);
    let animated = app(&mut h).root_project().clone();
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let label = ct_i18n::tr!("lottie-paint-fill", layer = 1_i64, number = 2_i64);
    h.get_by_role_and_label(Role::ColorWell, &label)
        .scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    h.query_all_by_role(Role::SpinButton)
        .find(|node| {
            node.accesskit_node()
                .value()
                .is_some_and(|value| value.starts_with("R "))
        })
        .expect("red channel in real color popup")
        .click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("200".into()));
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    app(&mut h).finish_live_edit();
    let mut expected = original.clone();
    expected.layers[0].shapes[1]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 0, 255, 255]);
    assert_eq!(artwork(&mut h, id), expected);
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &animated);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    check(&mut h, ct_model::Time::from_millis(50), [50, 0, 64, 255]);
    check(&mut h, ct_model::Time::from_millis(300), [50, 0, 64, 255]);
    assert_eq!(std::fs::read(&source).unwrap(), json.as_bytes());
    let path = directory.path().join("embedded-group-opacity.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        28
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    check(&mut h, ct_model::Time::from_millis(50), [0, 32, 32, 255]);
    check(&mut h, ct_model::Time::from_millis(300), [0, 64, 0, 255]);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    app(&mut h).doc.save_as(&path).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), app(&mut h).root_project());
}
