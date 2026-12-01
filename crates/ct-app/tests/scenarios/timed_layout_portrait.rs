//! A nested portrait lesson keeps its source clocks, styles and editable recipe.
use super::*;
use crate::failure_artifacts::FailureArtifacts;
use ct_i18n::tr;
use ct_model::timed_layout::{CameraShape, Preset};
use ct_model::{
    Clip, ClipId, ClipSource, Easing, FrameRate, Group, Project, Speed, Time, Timeline,
};
use egui::accesskit::Role;
use std::path::Path;

type Ui = Harness<'static, Option<EditorApp>>;

fn source(path: &Path, camera: bool) {
    let [width, height] = if camera { [96, 128] } else { [160, 90] };
    let settings = ct_media::VideoSettings {
        encoder: "ffv1".into(),
        width,
        height,
        frame_rate: FrameRate::new(8, 1),
        rate: ct_media::RateControl::Quality(0),
        preset: None,
        keyframe_interval: Some(8),
    };
    let mut writer = ct_media::MediaWriter::create(path, Some(&settings), None, &[]).unwrap();
    for frame in 0_u8..80 {
        let color = if camera {
            [24 + 6 * (frame / 16), 32, 144 + 6 * (frame % 16), 255]
        } else {
            [144 + 6 * (frame % 16), 24 + 6 * (frame / 16), 32, 255]
        };
        let mut rgba = color.repeat((width * height) as usize);
        for (right, bottom, marker) in [
            (false, false, [240, 220, 24, 255]),
            (true, false, [24, 220, 64, 255]),
            (false, true, [24, 220, 220, 255]),
            (true, true, [220, 24, 220, 255]),
        ] {
            let x0 = if right { width - width / 5 } else { 0 };
            let y0 = if bottom { height - height / 5 } else { 0 };
            for y in y0..y0 + height / 5 {
                for x in x0..x0 + width / 5 {
                    let at = ((y * width + x) * 4) as usize;
                    rgba[at..at + 4].copy_from_slice(&marker);
                }
            }
        }
        writer.write_video(&rgba, width, height).unwrap();
    }
    writer.finish().unwrap();
}

fn fixture(h: &mut Ui, paths: &[std::path::PathBuf; 2]) -> (ClipId, ClipId, ClipId) {
    app(h).import_files(paths.to_vec());
    run_until(h, |a| {
        paths.iter().all(|path| {
            a.root_project().media.iter().any(|item| {
                &item.path == path
                    && a.media.get(item.id).is_some_and(|entry| {
                        entry.status == ct_app::media_library::EntryStatus::Ready
                    })
            })
        })
    });
    app(h)
        .edit("Generated nested portrait lesson", |p| {
            p.settings.canvas = [400, 640];
            p.settings.frame_rate = FrameRate::new(12, 1);
            p.settings.background = [48, 56, 64, 255];
            let mut child = Timeline::with_tracks(2);
            for track in &mut child.tracks {
                track.magnetic = false;
            }
            let mut ids = Vec::new();
            for (index, path) in paths.iter().enumerate() {
                let media = p.media.iter().find(|item| &item.path == path).unwrap();
                let mut clip = Clip::new(
                    Time::from_millis(500),
                    Time::from_seconds(6.0),
                    ClipSource::Media {
                        media: media.id,
                        video_stream: Some(media.info.video[0].index),
                        audio_stream: None,
                    },
                    Time::from_millis(if index == 0 { 500 } else { 1000 }),
                    Some(Time::from_seconds(10.0)),
                );
                clip.name = Some(
                    if index == 0 {
                        "Portrait screen"
                    } else {
                        "Portrait camera"
                    }
                    .into(),
                );
                if index == 0 {
                    clip.effects.border = Some(ct_model::effects::Border {
                        color: [250, 220, 20, 255],
                        width: 4.0,
                    });
                    clip.effects.shadow = Some(ct_model::effects::DropShadow {
                        color: [0, 0, 0, 150],
                        offset: [7.0, 9.0],
                        blur: 3.0,
                    });
                } else {
                    clip.speed = Speed::from_ppm(1_250_000);
                }
                ids.push(child.insert_clip(index, clip)?);
            }
            let mut group = Clip::new(
                Time::from_seconds(1.0),
                Time::from_seconds(4.0),
                ClipSource::Group(Box::new(Group {
                    timeline: child,
                    canvas: Some([360, 640]),
                })),
                Time::from_millis(500),
                Some(Time::from_millis(6500)),
            );
            group.name = Some("Portrait lesson".into());
            group.speed = Speed::from_ppm(1_500_000);
            p.timeline.tracks[0].magnetic = false;
            let group = p.timeline.insert_clip(0, group)?;
            Ok((group, ids[0], ids[1]))
        })
        .unwrap()
}

fn button(h: &mut Ui, key: &str) {
    let label = tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_idle();
    let node = h.get_by_role_and_label(Role::Button, &label);
    assert!(!node.accesskit_node().is_disabled(), "enabled {key}");
    node.click();
    h.run_idle();
}

fn choice(h: &mut Ui, key: &str, option: &str) {
    let label = tr(key);
    h.get_by_role_and_label(Role::ComboBox, &label)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, &label).click();
    h.run_idle();
    h.get_by_label(&tr(option)).click();
    h.run_idle();
}

fn milliseconds(h: &mut Ui, key: &str, value: f64) {
    let label = tr(key);
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_idle();
    let (target_node, target_tree) = h
        .get_by_role_and_label(Role::SpinButton, &label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(value)),
        },
    ));
    h.run_idle();
}

fn open_review(h: &mut Ui, screen: ClipId, camera: ClipId) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    h.get_by_role_and_label(Role::TextInput, &tr("palette-placeholder"))
        .type_text(&tr("timed-layout-title"));
    h.run_idle();
    palette_canvas_media::palette_row(h, &tr("timed-layout-title")).click();
    h.run_idle();
    for (id, key) in [
        (screen, "timed-layout-screen"),
        (camera, "timed-layout-camera"),
    ] {
        let a = app(h);
        let at = a.project().timeline.find(id).unwrap();
        let clip = &a.project().timeline.tracks[at.track].clips[at.index];
        let label = format!(
            "{}: {} / {} / {}",
            tr(key),
            clip.name.as_deref().unwrap(),
            ct_i18n::tr!("timeline-track", index = (at.track + 1) as i64),
            clip.start.clock()
        );
        h.get_by_label(&label).click();
        h.run_idle();
    }
    button(h, "timed-layout-review");
    assert!(app(h).timed_layout_review.has_draft());
}

fn add_segment(h: &mut Ui, at: i64, preset: &str) {
    app(h).state.playhead = Time::from_millis(at);
    h.run_idle();
    button(h, "timed-layout-add");
    choice(h, "timed-layout-preset", preset);
    milliseconds(h, "timed-layout-transition", 500.0);
    // Change away and back through the real selector, rather than relying on its default.
    choice(h, "transition-easing", "behavior-ease-in");
    choice(h, "transition-easing", "behavior-ease-in-out");
}

pub fn flow() {
    let owned = FailureArtifacts::new("ct-e21-portrait-");
    let paths = [
        owned.path().join("portrait-screen.mkv"),
        owned.path().join("portrait-camera.mkv"),
    ];
    source(&paths[0], false);
    source(&paths[1], true);
    let original_bytes = paths.each_ref().map(|path| std::fs::read(path).unwrap());
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 1024.0));
    h.run_idle();
    let (group, screen, camera) = fixture(&mut h, &paths);
    app(&mut h).set_selection(vec![group]);
    h.run_idle();
    h.get_by_label(&tr("group-open")).click();
    h.run_idle();
    assert_eq!(app(&mut h).doc.editor.path(), [group]);
    assert_eq!(app(&mut h).project().settings.canvas, [360, 640]);
    app(&mut h).set_selection(vec![screen, camera]);
    app(&mut h).state.playhead = Time::from_millis(500);
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    open_review(&mut h, screen, camera);
    add_segment(&mut h, 2500, "timed-layout-top-bottom");
    add_segment(&mut h, 4500, "timed-layout-camera-only");
    choice(&mut h, "quick-layout-camera", "quick-layout-camera-circle");
    milliseconds(&mut h, "timed-layout-preview-time", 5500.0);
    button(&mut h, "timed-layout-preview");
    run_until(&mut h, |a| a.timed_layout_review.preview_ready());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    assert_eq!(app(&mut h).state.playhead, Time::from_millis(4500));
    assert_eq!(app(&mut h).state.selection, [screen, camera]);
    let label = tr("timed-layout-preview");
    h.get_by_role_and_label(Role::Image, &label).scroll_to_me();
    h.run_idle();
    let rect = h.get_by_role_and_label(Role::Image, &label).rect();
    assert!(rect.height() > 150.0 && (rect.width() / rect.height() - 9.0 / 16.0).abs() < 0.01);
    let image = h.render().unwrap();
    let pixel = image
        .get_pixel(
            rect.center().x.floor() as u32,
            rect.center().y.floor() as u32,
        )
        .0;
    assert!(
        pixel[2] > 140 && pixel[0] < 80 && pixel[1] < 80,
        "camera-only preview has the blue camera center: {pixel:?}"
    );
    screenshot(&mut h, "e21-nested-portrait-draft");
    button(&mut h, "prefs-apply");
    let after = app(&mut h).root_project().clone();
    assert_ne!(after, before);
    let child = after.timeline.at_path(&[group]).unwrap();
    for id in [screen, camera] {
        let clip = child.clip(id).unwrap();
        let old = before.timeline.at_path(&[group]).unwrap().clip(id).unwrap();
        assert_eq!(
            (
                &clip.source,
                clip.source_in,
                clip.speed,
                clip.duration,
                &clip.audio
            ),
            (
                &old.source,
                old.source_in,
                old.speed,
                old.duration,
                &old.audio
            )
        );
        let recipe = clip.timed_layout.as_ref().unwrap();
        assert_eq!(recipe.local_start, Time::ZERO);
        assert_eq!(recipe.sequence.duration, Time::from_seconds(6.0));
        assert_eq!(recipe.sequence.options.camera_shape, CameraShape::Circle);
        assert_eq!(
            recipe
                .sequence
                .segments
                .iter()
                .map(|s| (s.start, s.preset, s.transition, s.easing))
                .collect::<Vec<_>>(),
            vec![
                (
                    Time::ZERO,
                    Preset::PictureInPicture,
                    Time::ZERO,
                    Easing::EaseInOut
                ),
                (
                    Time::from_seconds(2.0),
                    Preset::TopBottom,
                    Time::from_millis(500),
                    Easing::EaseInOut
                ),
                (
                    Time::from_seconds(4.0),
                    Preset::CameraOnly,
                    Time::from_millis(500),
                    Easing::EaseInOut
                ),
            ]
        );
    }
    assert_eq!(
        child.clip(screen).unwrap().effects,
        before
            .timeline
            .at_path(&[group])
            .unwrap()
            .clip(screen)
            .unwrap()
            .effects
    );
    assert_eq!(
        child.clip(camera).unwrap().effects.mask.unwrap().shape,
        ct_model::effects::MaskShape::Ellipse
    );
    let parent = after.timeline.clip(group).unwrap();
    let old_parent = before.timeline.clip(group).unwrap();
    assert_eq!(
        (
            parent.start,
            parent.source_in,
            parent.speed,
            parent.duration,
            &parent.transform
        ),
        (
            old_parent.start,
            old_parent.source_in,
            old_parent.speed,
            old_parent.duration,
            &old_parent.transform
        )
    );
    let applied_history = app(&mut h).doc.editor.undo_id();
    button(&mut h, "prefs-close");
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &after);
    assert_eq!(app(&mut h).doc.editor.undo_id(), applied_history);
    let saved = owned.path().join("nested-portrait.ctproj");
    assert!(app(&mut h).save_to(&saved));
    let reopened = Project::load(&saved).unwrap();
    assert_eq!(reopened, after);
    open_review(&mut h, screen, camera);
    button(&mut h, "prefs-apply");
    assert_eq!(app(&mut h).root_project(), &reopened);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        applied_history,
        "reopening unchanged keys adds no history"
    );
    button(&mut h, "prefs-close");
    let mut focused_saved = reopened.clone();
    focused_saved.timeline = reopened.timeline.at_path(&[group]).unwrap().clone();
    focused_saved.settings.canvas = [360, 640];
    let recipe = ct_app::timed_layout::reopen(&focused_saved, screen, camera)
        .unwrap()
        .unwrap();
    assert_eq!(recipe.begin, Time::from_millis(500));
    assert_eq!(recipe.sequence.segments.len(), 3);
    drop(h);
    super::timed_layout_portrait_export::verify(&reopened, owned.path());
    for (path, bytes) in paths.iter().zip(original_bytes) {
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
    owned.close().unwrap();
}
