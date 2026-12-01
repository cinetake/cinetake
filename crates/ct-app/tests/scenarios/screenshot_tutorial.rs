//! Generated explicit files, real review controls, and the ordinary saved model.
use super::*;
use ct_model::{ClipSource, Time};
use egui::accesskit::Role;
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[path = "screenshot_tutorial/duplicate.rs"]
mod duplicate;

fn bmp(path: &Path, [width, height]: [u32; 2], bgr: [u8; 3]) -> Vec<u8> {
    assert_eq!((width * 3) % 4, 0, "fixture needs no row padding");
    let pixels = width * height * 3;
    let mut bytes = b"BM".to_vec();
    bytes.extend((54 + pixels).to_le_bytes());
    bytes.extend(0_u32.to_le_bytes());
    bytes.extend(54_u32.to_le_bytes());
    bytes.extend(40_u32.to_le_bytes());
    bytes.extend(width.to_le_bytes());
    bytes.extend(height.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(24_u16.to_le_bytes());
    bytes.extend(0_u32.to_le_bytes());
    bytes.extend(pixels.to_le_bytes());
    bytes.extend([0; 16]);
    for _ in 0..width * height {
        bytes.extend(bgr);
    }
    std::fs::write(path, &bytes).unwrap();
    bytes
}

fn open(h: &mut Harness<'static, Option<EditorApp>>) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(h).state.palette.as_mut().unwrap().query = Action::CreateScreenshotTutorial.label();
    h.run_idle();
    h.key_press(Key::Enter);
    h.run_idle();
    assert!(app(h).screenshot_tutorial.is_open());
}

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
    let owned = crate::failure_artifacts::FailureArtifacts::new("ct-screenshot-tutorial-");
    let first = owned.path().join("first.bmp");
    let second = owned.path().join("second.bmp");
    let originals = [
        bmp(&first, [128, 72], [40, 60, 230]),
        bmp(&second, [72, 128], [220, 80, 40]),
    ];
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    h.run_idle();
    let existing = app(&mut h)
        .edit("Generated base", |project| {
            project.settings.canvas = [160, 90];
            project.timeline.insert_clip(
                0,
                ct_model::Clip::new(
                    Time::ZERO,
                    Time::from_seconds(9.0),
                    ClipSource::Color([40, 40, 40, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    let baseline = app(&mut h).root_project().clone();
    let before_history = app(&mut h).doc.editor.undo_id();
    let ctx = h.ctx.clone();

    open(&mut h);
    ct_app::screenshot_tutorial::submit_paths(app(&mut h), vec![first.clone()], &ctx);
    assert!(app(&mut h).screenshot_tutorial.busy());
    // Same document and contents, but a different editor owner.
    app(&mut h).doc.editor = ct_app::scoped_editor::ScopedEditor::new(baseline.clone());
    run_until(&mut h, |app| !app.screenshot_tutorial.busy());
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert!(app(&mut h).doc.editor.undo_id().is_none());
    assert!(
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("tutorial-insert"))
            .accesskit_node()
            .is_disabled()
    );
    click(&mut h, Role::Button, "tutorial-close");

    open(&mut h);
    ct_app::screenshot_tutorial::submit_paths(
        app(&mut h),
        vec![first.clone(), second.clone()],
        &ctx,
    );
    run_until(&mut h, |app| !app.screenshot_tutorial.busy());
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert!(before_history.is_some());
    // The first newly analyzed step starts selected. Move it below the second.
    click(&mut h, Role::Button, "tutorial-down");
    click(&mut h, Role::TextInput, "tutorial-label");
    h.event(egui::Event::Text("Review the generated screenshot".into()));
    h.run_idle();
    click(&mut h, Role::CheckBox, "tutorial-focus");
    click(&mut h, Role::CheckBox, "tutorial-click");
    let preview = ct_i18n::tr("tutorial-preview");
    h.get_by_role_and_label(Role::Image, &preview)
        .scroll_to_me();
    h.run_idle();
    let center = h
        .get_by_role_and_label(Role::Image, &preview)
        .rect()
        .center();
    let pixels = h.render().unwrap();
    let center = pixels.get_pixel(center.x as u32, center.y as u32).0;
    assert_eq!(center, [230, 60, 40, 255]);
    screenshot(&mut h, "e24-tutorial-draft-preview");
    let first_row = format!("1 · {} · second.bmp", Time::ZERO.clock());
    h.get_by_label(&first_row).scroll_to_me();
    h.run_idle();
    h.get_by_label(&first_row).click();
    h.run_idle();
    click(&mut h, Role::Button, "tutorial-dissolve");
    click(&mut h, Role::Button, "tutorial-insert");
    assert!(!app(&mut h).screenshot_tutorial.is_open());
    let inserted = app(&mut h).root_project().clone();
    assert_eq!(inserted.media.len(), 2);
    assert_eq!(inserted.timeline.tracks[0], baseline.timeline.tracks[0]);
    assert_eq!(
        inserted.timeline.clip(existing),
        baseline.timeline.clip(existing)
    );
    let new_tracks = &inserted.timeline.tracks[baseline.timeline.tracks.len()..];
    assert_eq!(new_tracks.len(), 4);
    assert!(new_tracks.iter().all(|track| !track.magnetic));
    let images = &new_tracks[0].clips;
    assert_eq!(images.len(), 2);
    assert_eq!(
        new_tracks[0].transition_between(0).unwrap().duration,
        Time::from_millis(300)
    );
    for (index, path) in [second.as_path(), first.as_path()].into_iter().enumerate() {
        let clip = &images[index];
        let ClipSource::Media { media, .. } = clip.source else {
            panic!("expected editable screenshot");
        };
        assert_eq!(
            inserted.media(media).unwrap().path,
            path.canonicalize().unwrap()
        );
        assert_eq!(clip.start, Time::from_seconds(1.0 + index as f64 * 3.0));
        assert_eq!(clip.duration, Time::from_seconds(3.0));
    }
    assert_eq!(new_tracks[1].clips[0].start, Time::from_seconds(4.0));
    assert_eq!(new_tracks[2].clips[0].start, Time::from_seconds(5.5));
    let ClipSource::Annotation(label) = &new_tracks[3].clips[0].source else {
        panic!("expected an editable label");
    };
    assert_eq!(
        label.text.as_ref().unwrap().text,
        "Review the generated screenshot"
    );
    assert_eq!(app(&mut h).state.selection.len(), 5);
    let exported =
        ct_engine::export::render_frame(&inserted, Time::from_seconds(4.5), [160, 90], None)
            .unwrap();
    let middle = (45 * 160 + 80) * 4;
    assert_eq!(exported[middle..middle + 4], center);

    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert!(app(&mut h).doc.editor.undo_id().is_none());
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &inserted);
    let saved = owned.path().join("tutorial.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    assert_eq!(ct_model::Project::load(&saved).unwrap(), inserted);

    let cancel = AtomicBool::new(false);
    let pack = owned.path().join("tutorial.ctpack");
    ct_app::project_package::pack(&inserted, &pack, &cancel, |_| {}).unwrap();
    let relocated =
        ct_app::project_package::unpack(&pack, &owned.path().join("relocated"), &cancel, |_| {})
            .unwrap();
    let reopened = ct_model::Project::load(&relocated).unwrap();
    assert_eq!(reopened.timeline, inserted.timeline);
    for (index, path) in [first, second].iter().enumerate() {
        assert_eq!(std::fs::read(path).unwrap(), originals[index]);
        let original = inserted
            .media
            .iter()
            .find(|item| item.path.file_name() == path.file_name())
            .unwrap();
        let relocated = reopened.media(original.id).unwrap();
        assert_ne!(original.path, relocated.path);
        assert_eq!(std::fs::read(&relocated.path).unwrap(), originals[index]);
    }
}

#[test]
fn screenshot_tutorial_preview_uses_captured_composition_camera_time_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    use ct_model::camera::{CameraView, CompositionCamera};
    use ct_model::{Animatable, Easing, Keyframe};

    fn relative_time(h: &mut Harness<'static, Option<EditorApp>>, milliseconds: f64) {
        let label = ct_i18n::tr("tutorial-preview-time");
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
                data: Some(egui::accesskit::ActionData::NumericValue(milliseconds)),
            },
        ));
        h.run_idle();
    }

    fn preview_pixels(h: &mut Harness<'static, Option<EditorApp>>) -> [[u8; 4]; 2] {
        let label = ct_i18n::tr("tutorial-preview");
        h.get_by_role_and_label(Role::Image, &label).scroll_to_me();
        h.run_idle();
        let rect = h.get_by_role_and_label(Role::Image, &label).rect();
        assert!(rect.width() > 100.0 && rect.height() > 50.0);
        let image = h.render().unwrap();
        [0.25_f32, 0.75].map(|x| {
            image
                .get_pixel(
                    (rect.left() + x * rect.width()).floor() as u32,
                    (rect.top() + 0.5 * rect.height()).floor() as u32,
                )
                .0
        })
    }

    let owned = crate::failure_artifacts::FailureArtifacts::new("ct-e24-preview-camera-");
    let source = owned.path().join("two-color.bmp");
    // The existing BMP helper writes BGR. Each half has constant interior pixels,
    // independent of resampling at the image boundary or UI display resolution.
    let mut original_bytes = bmp(&source, [160, 90], [40, 60, 230]);
    for y in 0..90 {
        for x in 80..160 {
            let at = 54 + (y * 160 + x) * 3;
            original_bytes[at..at + 3].copy_from_slice(&[220, 80, 40]);
        }
    }
    std::fs::write(&source, &original_bytes).unwrap();
    let original_modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let left = CameraView {
        center: [0.25, 0.5],
        extent: 0.5,
    };
    let right = CameraView {
        center: [0.75, 0.5],
        extent: 0.5,
    };
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    h.run_idle();
    app(&mut h)
        .edit("Generated tutorial camera fixture", |project| {
            project.settings.canvas = [160, 90];
            project.timeline.camera = Some(CompositionCamera {
                view: Animatable {
                    value: left,
                    keyframes: [(0, left), (1000, right), (2000, left)]
                        .map(|(at, value)| Keyframe {
                            time: Time::from_millis(at),
                            value,
                            easing: Easing::Hold,
                        })
                        .to_vec(),
                },
            });
            project.timeline.insert_clip(
                0,
                ct_model::Clip::new(
                    Time::ZERO,
                    Time::from_seconds(9.0),
                    ClipSource::Color([32, 190, 60, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            Ok(())
        })
        .unwrap();
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    h.run_idle();
    let baseline = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let revision = app(&mut h).doc.editor.revision();
    let selection = app(&mut h).state.selection.clone();
    let settings = app(&mut h).settings.clone();
    let camera = baseline.timeline.camera.as_ref().unwrap();
    assert_eq!(camera.at(Time::ZERO), left);
    assert_eq!(camera.at(Time::from_seconds(1.0)), right);
    assert_eq!(camera.at(Time::from_seconds(2.0)), left);
    let ctx = h.ctx.clone();
    open(&mut h);
    ct_app::screenshot_tutorial::submit_paths(app(&mut h), vec![source.clone()], &ctx);
    run_until(&mut h, |a| !a.screenshot_tutorial.busy());
    h.run_idle();
    // Opening captured 1 s. Later playhead movement must not move either the
    // isolated camera sample or the eventual inserted tutorial.
    app(&mut h).state.playhead = Time::from_millis(3500);
    h.run_idle();
    relative_time(&mut h, 0.0);
    let at_insertion = preview_pixels(&mut h);
    assert_eq!(
        at_insertion,
        [[40, 80, 220, 255]; 2],
        "relative zero uses the right-hand camera at the captured insertion time"
    );
    relative_time(&mut h, 1000.0);
    let later = preview_pixels(&mut h);
    assert_eq!(
        later,
        [[230, 60, 40, 255]; 2],
        "relative one second samples camera time two seconds"
    );
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
    assert_eq!(app(&mut h).state.selection, selection);
    assert_eq!(app(&mut h).state.playhead, Time::from_millis(3500));
    assert_eq!(app(&mut h).settings, settings);
    screenshot(&mut h, "e24-tutorial-preview-camera-relative-en");

    click(&mut h, Role::Button, "tutorial-insert");
    assert!(!app(&mut h).screenshot_tutorial.is_open());
    let inserted = app(&mut h).root_project().clone();
    assert_eq!(inserted.timeline.camera, baseline.timeline.camera);
    assert_eq!(inserted.timeline.tracks[0], baseline.timeline.tracks[0]);
    assert_eq!(
        inserted.timeline.tracks.len(),
        baseline.timeline.tracks.len() + 1
    );
    let image = &inserted.timeline.tracks.last().unwrap().clips[0];
    assert_eq!(image.start, Time::from_seconds(1.0));
    assert_eq!(image.duration, Time::from_seconds(3.0));
    assert!(!inserted.timeline.tracks.last().unwrap().camera_exempt);
    assert_eq!(app(&mut h).doc.editor.revision(), revision + 1);
    let applied_history = app(&mut h).doc.editor.undo_id();
    assert_ne!(applied_history, history);
    for (time, preview) in [(1000, at_insertion), (2000, later)] {
        let frame =
            ct_engine::export::render_frame(&inserted, Time::from_millis(time), [160, 90], None)
                .unwrap();
        for (x, expected) in [40, 120].into_iter().zip(preview) {
            let at = (45 * 160 + x) * 4;
            assert_eq!(
                frame[at..at + 4],
                expected,
                "post-Apply frame agrees with isolated preview at {time} ms, x={x}"
            );
        }
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &inserted);
    assert_eq!(app(&mut h).doc.editor.undo_id(), applied_history);
    assert_eq!(std::fs::read(&source).unwrap(), original_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        original_modified
    );
    assert!(!app(&mut h).player.is_playing());
    drop(h);
    owned.close().unwrap();
}

#[test]
fn screenshot_tutorial_jpeg_orientation_survives_preview_apply_and_pack() {
    jpeg_orientation_flow(6, false, [2, 0, 3, 1], "clockwise");
}

#[test]
fn screenshot_tutorial_jpeg_reflection_survives_preview_apply_and_pack() {
    // Tag 5 transposes the original image: A/B/C/D becomes A/C/B/D.
    // This distinguishes reflection after rotation from the opposite order.
    jpeg_orientation_flow(5, true, [0, 2, 1, 3], "transposed");
}

fn jpeg_orientation_flow(tag: u16, mirrored: bool, quadrants: [usize; 4], name: &str) {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());

    fn check(actual: [u8; 4], expected: [u8; 4]) {
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "oriented interior pixel: {actual:?}, expected {expected:?}"
        );
    }

    fn view_pixels(h: &mut Harness<'static, Option<EditorApp>>, rect: egui::Rect) -> [[u8; 4]; 4] {
        assert!(rect.width() > 40.0 && rect.height() > 60.0);
        let rendered = h.render().unwrap();
        [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]].map(|[x, y]| {
            rendered
                .get_pixel(
                    (rect.left() + rect.width() * x) as u32,
                    (rect.top() + rect.height() * y) as u32,
                )
                .0
        })
    }

    fn canvas(
        h: &mut Harness<'static, Option<EditorApp>>,
        id: ct_model::ClipId,
        expected: [[u8; 4]; 4],
    ) {
        app(h).state.selection.clear();
        app(h).state.playhead = Time::from_millis(500);
        run_until(h, |app| {
            !app.player.is_playing()
                && app.player.position() == Time::from_millis(500)
                && app.player.frame(id).is_some()
                && app.player.frames_ready()
        });
        let rect = app(h).state.canvas.last_view;
        for (actual, expected) in view_pixels(h, rect).into_iter().zip(expected) {
            check(actual, expected);
        }
    }

    let owned = crate::failure_artifacts::FailureArtifacts::new("ct-e24-jpeg-orientation-");
    let bitmap = owned.path().join("quadrants.bmp");
    let plain = owned.path().join("plain.jpg");
    let source = owned.path().join(format!("{name}.jpg"));
    let colors = [[230, 60, 40], [40, 200, 60], [40, 80, 220], [220, 200, 40]];
    let mut pixels = bmp(&bitmap, [96, 64], [0; 3]);
    for y in 0..64 {
        for x in 0..96 {
            // BMP rows are bottom-up. Store four asymmetric display quadrants.
            let color = colors[usize::from(y < 32) * 2 + usize::from(x >= 48)];
            let at = 54 + (y * 96 + x) * 3;
            pixels[at..at + 3].copy_from_slice(&[color[2], color[1], color[0]]);
        }
    }
    std::fs::write(&bitmap, pixels).unwrap();
    let mut command = std::process::Command::new(crate::ffmpeg_tools::tool("ffmpeg"));
    command
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-n", "-i"])
        .arg(&bitmap)
        .args([
            "-frames:v",
            "1",
            "-c:v",
            "mjpeg",
            "-pix_fmt",
            "yuvj444p",
            "-q:v",
            "2",
            "-update",
            "1",
        ])
        .arg(&plain);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "generated JPEG: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let jpeg = std::fs::read(&plain).unwrap();
    assert!(jpeg.starts_with(&[0xff, 0xd8]));
    // One little-endian IFD0 SHORT orientation, without rewriting JPEG pixels.
    let mut app1 = b"Exif\0\0II\x2a\0".to_vec();
    app1.extend(8_u32.to_le_bytes());
    app1.extend(1_u16.to_le_bytes());
    app1.extend(0x0112_u16.to_le_bytes());
    app1.extend(3_u16.to_le_bytes());
    app1.extend(1_u32.to_le_bytes());
    app1.extend(tag.to_le_bytes());
    app1.extend([0; 2]);
    app1.extend(0_u32.to_le_bytes());
    let mut original = jpeg[..2].to_vec();
    original.extend([0xff, 0xe1]);
    original.extend(u16::try_from(app1.len() + 2).unwrap().to_be_bytes());
    original.extend(app1);
    original.extend_from_slice(&jpeg[2..]);
    std::fs::write(&source, &original).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let reference = ct_media::VideoDecoder::open(&plain, None)
        .unwrap()
        .next_frame()
        .unwrap()
        .unwrap();
    assert_eq!([reference.width, reference.height], [96, 64]);
    let stored = [[24, 16], [72, 16], [24, 48], [72, 48]].map(|[x, y]| reference.pixel(x, y));
    for (pixel, color) in stored.into_iter().zip(colors) {
        assert!(
            pixel[..3]
                .iter()
                .zip(color)
                .all(|(a, b)| a.abs_diff(b) < 12)
        );
    }
    let expected = quadrants.map(|index| stored[index]);

    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    h.run_idle();
    app(&mut h)
        .edit("Generated portrait tutorial canvas", |project| {
            project.settings.canvas = [64, 96];
            Ok(())
        })
        .unwrap();
    let baseline = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let ctx = h.ctx.clone();
    open(&mut h);
    ct_app::screenshot_tutorial::submit_paths(app(&mut h), vec![source.clone()], &ctx);
    run_until(&mut h, |app| !app.screenshot_tutorial.busy());
    let preview = ct_i18n::tr("tutorial-preview");
    h.get_by_role_and_label(Role::Image, &preview)
        .scroll_to_me();
    h.run_idle();
    let rect = h.get_by_role_and_label(Role::Image, &preview).rect();
    for (actual, expected) in view_pixels(&mut h, rect).into_iter().zip(expected) {
        check(actual, expected);
    }
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    screenshot(&mut h, &format!("e24-jpeg-{name}-preview-en"));
    click(&mut h, Role::Button, "tutorial-insert");
    assert!(!app(&mut h).screenshot_tutorial.is_open());
    let inserted = app(&mut h).root_project().clone();
    assert_eq!(inserted.media.len(), 1);
    assert_eq!(inserted.required_version(), if mirrored { 3 } else { 1 });
    let item = &inserted.media[0];
    assert_eq!(item.path, source.canonicalize().unwrap());
    assert_eq!(
        [item.info.video[0].width, item.info.video[0].height],
        [96, 64]
    );
    assert_eq!(item.info.video[0].rotation, 90);
    assert_eq!(item.info.video[0].display_size(), [64, 96]);
    let clip = &inserted.timeline.tracks.last().unwrap().clips[0];
    assert!(matches!(clip.source, ClipSource::Media { .. }));
    if mirrored {
        assert_eq!(
            clip.transform.corner_pin.as_ref().unwrap().at(Time::ZERO),
            [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
            "the reflection stays an ordinary editable clip transform"
        );
    } else {
        assert!(clip.transform.corner_pin.is_none());
    }
    let id = clip.id;
    canvas(&mut h, id, expected);
    let frame =
        ct_engine::export::render_frame(&inserted, Time::from_millis(500), [64, 96], None).unwrap();
    for ([x, y], expected) in [[16, 24], [48, 24], [16, 72], [48, 72]]
        .into_iter()
        .zip(expected)
    {
        check(
            frame[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4]
                .try_into()
                .unwrap(),
            expected,
        );
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &baseline);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &inserted);
    let saved = owned.path().join("oriented.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    assert_eq!(ct_model::Project::load(&saved).unwrap(), inserted);
    app(&mut h).request(ct_app::app::Pending::Open(Some(saved)));
    assert!(app(&mut h).state.pending.is_none());
    canvas(&mut h, id, expected);
    let cancel = AtomicBool::new(false);
    let package = owned.path().join("oriented.ctpack");
    ct_app::project_package::pack(&inserted, &package, &cancel, |_| {}).unwrap();
    let relocated =
        ct_app::project_package::unpack(&package, &owned.path().join("relocated"), &cancel, |_| {})
            .unwrap();
    let reopened = ct_model::Project::load(&relocated).unwrap();
    assert_eq!(reopened.timeline, inserted.timeline);
    assert_eq!(reopened.media[0].info, item.info);
    assert_ne!(reopened.media[0].path, item.path);
    assert_eq!(std::fs::read(&reopened.media[0].path).unwrap(), original);
    app(&mut h).request(ct_app::app::Pending::Open(Some(relocated)));
    assert!(app(&mut h).state.pending.is_none());
    canvas(&mut h, id, expected);
    assert_eq!(
        ct_engine::export::render_frame(&reopened, Time::from_millis(500), [64, 96], None).unwrap(),
        frame
    );
    assert_eq!(std::fs::read(&source).unwrap(), original);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(h);
    owned.close().unwrap();
}
