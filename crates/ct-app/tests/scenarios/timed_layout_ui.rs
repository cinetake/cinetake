use super::*;
use crate::{failure_artifacts::FailureArtifacts, p4_stream_mux};
use ct_model::{ClipId, Project, Time};
use egui::accesskit::Role;

fn button(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_idle();
    let node = h.get_by_role_and_label(Role::Button, &label);
    assert!(!node.accesskit_node().is_disabled(), "enabled {key}");
    node.click();
    h.run_idle();
}

fn role_name(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId, key: &str) -> String {
    let a = app(h);
    let at = a.project().timeline.find(id).unwrap();
    let clip = &a.project().timeline.tracks[at.track].clips[at.index];
    format!(
        "{}: {} / {} / {}",
        ct_i18n::tr(key),
        clip.name.as_deref().unwrap(),
        ct_i18n::tr!("timeline-track", index = (at.track + 1) as i64),
        clip.start.clock()
    )
}

pub fn flow() {
    let owned = FailureArtifacts::new("ct-e21-ui-");
    let a = owned.path().join("a.wav");
    let b = owned.path().join("b.wav");
    p4_stream_mux::write_wav(&a, &vec![0; 64_000]);
    p4_stream_mux::write_wav(&b, &vec![0; 64_000]);
    let original = p4_stream_mux::mux(owned.path(), &a, &b, "4");
    // The shared stream fixture is black; a generated solid red picture makes
    // actual draft/export visibility measurable without user media.
    let source = owned.path().join("layout-red.mkv");
    let output = std::process::Command::new(crate::ffmpeg_tools::tool("ffmpeg"))
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-n",
            "-copyts",
            "-i",
        ])
        .arg(&original)
        .args([
            "-map",
            "0",
            "-vf",
            "drawbox=color=0xff4040:t=fill",
            "-c:v",
            "ffv1",
            "-c:a",
            "copy",
        ])
        .arg(&source)
        .output()
        .unwrap();
    std::fs::write(owned.path().join("recolor.stderr.log"), &output.stderr).unwrap();
    assert!(
        output.status.success(),
        "owned fixture recolor: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let source_bytes = std::fs::read(&source).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    h.run_idle();
    app(&mut h).import_files(vec![source.clone()]);
    run_until(&mut h, |app| {
        app.root_project().media.iter().any(|item| {
            item.path == source
                && app.media.get(item.id).is_some_and(|entry| {
                    entry.status == ct_app::media_library::EntryStatus::Ready
                        && entry.waveform.is_some()
                })
        })
    });
    let media = app(&mut h)
        .root_project()
        .media
        .iter()
        .find(|item| item.path == source)
        .unwrap()
        .id;
    app(&mut h)
        .edit("Generated layout tracks", |p| {
            while p.timeline.tracks.len() < 2 {
                p.timeline.add_track(p.timeline.tracks.len());
            }
            for track in &mut p.timeline.tracks[..2] {
                track.magnetic = false;
            }
            Ok(())
        })
        .unwrap();
    let screen = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    let camera = app(&mut h)
        .add_media_to_timeline(media, 1, Time::ZERO)
        .unwrap();
    app(&mut h)
        .edit("Generated layout names", |p| {
            for (id, name) in [(screen, "Layout screen"), (camera, "Layout camera")] {
                let at = p.timeline.find(id).unwrap();
                let clip = &mut p.timeline.tracks[at.track].clips[at.index];
                clip.name = Some(name.into());
                clip.duration = Time::from_millis(3000);
            }
            Ok(())
        })
        .unwrap();
    app(&mut h).set_selection(vec![screen, camera]);
    app(&mut h).state.playhead = Time::from_millis(1000);
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let selection = app(&mut h).state.selection.clone();
    let playhead = app(&mut h).state.playhead;
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    let query = ct_i18n::tr("palette-placeholder");
    let title = ct_i18n::tr("timed-layout-title");
    h.get_by_role_and_label(Role::TextInput, &query)
        .type_text(&title);
    h.run_idle();
    palette_canvas_media::palette_row(&h, &title).click();
    h.run_idle();
    assert!(app(&mut h).timed_layout_review.is_open());
    assert!(!app(&mut h).timed_layout_review.has_draft());
    let screen_label = role_name(&mut h, screen, "timed-layout-screen");
    h.get_by_label(&screen_label).click();
    h.run_idle();
    let camera_label = role_name(&mut h, camera, "timed-layout-camera");
    h.get_by_label(&camera_label).click();
    h.run_idle();
    button(&mut h, "timed-layout-review");
    assert!(app(&mut h).timed_layout_review.has_draft());
    button(&mut h, "timed-layout-add");
    let preset = ct_i18n::tr("timed-layout-preset");
    h.get_by_role_and_label(Role::ComboBox, &preset)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, &preset).click();
    h.run_idle();
    let side = ct_i18n::tr("timed-layout-side-by-side");
    h.get_by_label(&side).click();
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    button(&mut h, "timed-layout-preview");
    run_until(&mut h, |a| a.timed_layout_review.preview_ready());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).state.playhead, playhead);
    assert_eq!(app(&mut h).state.selection, selection);
    let preview_label = ct_i18n::tr("timed-layout-preview");
    h.get_by_role_and_label(Role::Image, &preview_label)
        .scroll_to_me();
    h.run_idle();
    let preview_rect = h.get_by_role_and_label(Role::Image, &preview_label).rect();
    assert!(preview_rect.width() > 100.0 && preview_rect.height() > 100.0);
    let preview_image = h.render().unwrap();
    let positions = [(0.25_f32, 0.5_f32), (0.5, 0.5), (0.75, 0.5)];
    let preview_pixels = positions.map(|(x, y)| {
        let px = (preview_rect.left() + x * preview_rect.width()).floor() as u32;
        let py = (preview_rect.top() + y * preview_rect.height()).floor() as u32;
        preview_image.get_pixel(px, py).0
    });
    assert!(
        preview_pixels
            .iter()
            .any(|p| p[0] > 200 && p[1] < 100 && p[2] < 100),
        "the isolated draft must contain the generated red picture"
    );
    screenshot(&mut h, "e21-layout-draft-preview");
    button(&mut h, "prefs-apply");
    let after = app(&mut h).root_project().clone();
    assert_ne!(after, before);
    let exported = ct_engine::export::render_frame(&after, playhead, [640, 360], None).unwrap();
    for ((x, y), preview_pixel) in positions.into_iter().zip(preview_pixels) {
        let at = (((y * 360.0).floor() as usize) * 640 + (x * 640.0).floor() as usize) * 4;
        assert_eq!(
            preview_pixel[..3],
            exported[at..at + 3],
            "interior draft image agrees with the actual post-Apply frame export"
        );
    }
    for id in [screen, camera] {
        let recipe = after
            .timeline
            .clip(id)
            .unwrap()
            .timed_layout
            .as_ref()
            .unwrap();
        assert_eq!(recipe.sequence.segments.len(), 2);
        assert_eq!(recipe.sequence.segments[1].start, Time::from_millis(1000));
        assert_eq!(
            recipe.sequence.segments[1].preset,
            ct_model::timed_layout::Preset::SideBySide
        );
        assert_eq!(
            after.timeline.clip(id).unwrap().source,
            before.timeline.clip(id).unwrap().source
        );
    }
    let applied_history = app(&mut h).doc.editor.undo_id();
    assert_ne!(applied_history, history);
    button(&mut h, "prefs-close");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &after);
    let path = owned.path().join("timed-layout.ctproj");
    assert!(app(&mut h).save_to(&path));
    assert_eq!(Project::load(&path).unwrap(), after);
    ct_app::timed_layout_review::open(app(&mut h));
    h.run_idle();
    h.get_by_label(&screen_label).click();
    h.run_idle();
    h.get_by_label(&camera_label).click();
    h.run_idle();
    button(&mut h, "timed-layout-review");
    assert!(app(&mut h).timed_layout_review.has_draft());
    button(&mut h, "prefs-apply");
    assert_eq!(app(&mut h).root_project(), &after);
    assert_eq!(app(&mut h).doc.editor.undo_id(), applied_history);
    app(&mut h).set_selection(vec![screen]);
    app(&mut h).set_selection(vec![screen, camera]);
    h.run_idle();
    assert!(!ct_app::timed_layout_review::can_apply(app(&mut h)));
    assert!(!ct_app::timed_layout_review::apply(app(&mut h)));
    assert_eq!(app(&mut h).root_project(), &after);
    assert_eq!(app(&mut h).doc.editor.undo_id(), applied_history);
    button(&mut h, "timed-layout-review");
    app(&mut h)
        .edit("Lock layout camera", |project| {
            let at = project.timeline.find(camera).unwrap();
            project.timeline.tracks[at.track].locked = true;
            Ok(())
        })
        .unwrap();
    h.run_idle();
    let locked = app(&mut h).root_project().clone();
    let locked_history = app(&mut h).doc.editor.undo_id();
    assert!(!ct_app::timed_layout_review::apply(app(&mut h)));
    assert_eq!(app(&mut h).root_project(), &locked);
    assert_eq!(app(&mut h).doc.editor.undo_id(), locked_history);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &after);
    assert_eq!(app(&mut h).doc.editor.undo_id(), applied_history);
    button(&mut h, "timed-layout-review");
    // Equal content/revision is not the strong owner of this opened draft.
    let replacement = app(&mut h).doc.editor.clone();
    app(&mut h).doc.editor = replacement;
    assert!(!ct_app::timed_layout_review::apply(app(&mut h)));
    assert_eq!(app(&mut h).root_project(), &after);
    assert_eq!(app(&mut h).doc.editor.undo_id(), applied_history);
    button(&mut h, "prefs-close");
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    drop(h);
    owned.close().unwrap();
}

#[test]
fn timed_layout_missing_camera_screen_only_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    use ct_model::timed_layout::{Channels, Preset};
    use std::path::Path;
    use std::sync::Arc;

    fn generated_source(path: &Path, color: [u8; 4]) {
        let video = ct_media::VideoSettings {
            encoder: "ffv1".into(),
            width: 160,
            height: 90,
            frame_rate: ct_model::FrameRate::new(8, 1),
            rate: ct_media::RateControl::Quality(0),
            preset: None,
            keyframe_interval: Some(8),
        };
        let audio = ct_media::AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 16_000,
            channels: 1,
            bitrate: None,
        };
        let mut writer =
            ct_media::MediaWriter::create(path, Some(&video), Some(&audio), &[]).unwrap();
        let pixels = color.repeat(160 * 90);
        let samples: Vec<f32> = (0..2000)
            .map(|index| ((index % 127) as f32 - 63.0) / 4096.0)
            .collect();
        for _ in 0..32 {
            writer.write_video(&pixels, 160, 90).unwrap();
            writer.write_audio(&samples).unwrap();
        }
        writer.finish().unwrap();
    }

    fn open_roles(h: &mut Harness<'static, Option<EditorApp>>, screen: ClipId, camera: ClipId) {
        app(h).set_selection(vec![screen, camera]);
        h.run_idle();
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_idle();
        h.get_by_role_and_label(Role::TextInput, &ct_i18n::tr("palette-placeholder"))
            .type_text(&ct_i18n::tr("timed-layout-title"));
        h.run_idle();
        palette_canvas_media::palette_row(h, &ct_i18n::tr("timed-layout-title")).click();
        h.run_idle();
        for (id, key) in [
            (screen, "timed-layout-screen"),
            (camera, "timed-layout-camera"),
        ] {
            let label = role_name(h, id, key);
            h.get_by_label(&label).scroll_to_me();
            h.run_idle();
            h.get_by_label(&label).click();
            h.run_idle();
        }
    }

    let owned = FailureArtifacts::new("ct-e21-camera-fallback-ui-");
    let paths = [
        owned.path().join("screen.mkv"),
        owned.path().join("camera.mkv"),
    ];
    generated_source(&paths[0], [224, 32, 48, 255]);
    generated_source(&paths[1], [32, 48, 224, 255]);
    let bytes = paths.each_ref().map(|path| std::fs::read(path).unwrap());
    let screen_modified = std::fs::metadata(&paths[0]).unwrap().modified().unwrap();
    let saved = owned.path().join("saved-layout.ctproj");

    // Establish a real saved pair while both owned sources are available. Drop
    // all decoders before making the generated camera file unavailable on Windows.
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 1000.0));
    h.run_idle();
    app(&mut h).import_files(paths.to_vec());
    run_until(&mut h, |a| {
        paths.iter().all(|path| {
            a.root_project().media.iter().any(|item| {
                &item.path == path
                    && a.media.get(item.id).is_some_and(|entry| {
                        entry.status == ct_app::media_library::EntryStatus::Ready
                            && entry.waveform.is_some()
                    })
            })
        })
    });
    let media = paths.each_ref().map(|path| {
        app(&mut h)
            .root_project()
            .media
            .iter()
            .find(|item| &item.path == path)
            .unwrap()
            .id
    });
    app(&mut h)
        .edit("Generated fallback tracks", |project| {
            project.settings.canvas = [640, 360];
            while project.timeline.tracks.len() < 2 {
                project.timeline.add_track(project.timeline.tracks.len());
            }
            for track in &mut project.timeline.tracks[..2] {
                track.magnetic = false;
            }
            Ok(())
        })
        .unwrap();
    let screen = app(&mut h)
        .add_media_to_timeline(media[0], 0, Time::ZERO)
        .unwrap();
    let camera = app(&mut h)
        .add_media_to_timeline(media[1], 1, Time::ZERO)
        .unwrap();
    app(&mut h)
        .edit("Generated fallback clip settings", |project| {
            for (id, name, volume) in [
                (screen, "Fallback screen", 0.75),
                (camera, "Fallback camera", 0.5),
            ] {
                let at = project.timeline.find(id).unwrap();
                let clip = &mut project.timeline.tracks[at.track].clips[at.index];
                clip.name = Some(name.into());
                clip.duration = Time::from_millis(3000);
                clip.audio.volume.value = volume;
                clip.audio.fade_in = Time::from_millis(100);
                clip.audio.fade_out = Time::from_millis(200);
                assert!(
                    clip.source.has_audio(),
                    "the fixture really retains ordinary audio"
                );
            }
            Ok(())
        })
        .unwrap();
    app(&mut h).state.playhead = Time::from_millis(1000);
    open_roles(&mut h, screen, camera);
    button(&mut h, "timed-layout-review");
    button(&mut h, "timed-layout-add");
    let preset = ct_i18n::tr("timed-layout-preset");
    h.get_by_role_and_label(Role::ComboBox, &preset)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, &preset).click();
    h.run_idle();
    h.get_by_label(&ct_i18n::tr("timed-layout-side-by-side"))
        .click();
    h.run_idle();
    button(&mut h, "prefs-apply");
    button(&mut h, "prefs-close");
    let original = app(&mut h).root_project().clone();
    let original_request = ct_app::timed_layout::reopen(&original, screen, camera)
        .unwrap()
        .unwrap();
    assert_eq!(original_request.sequence.segments.len(), 2);
    assert_eq!(
        original_request.sequence.segments[0].preset,
        Preset::PictureInPicture
    );
    assert_eq!(
        original_request.sequence.segments[1].preset,
        Preset::SideBySide
    );
    assert!(app(&mut h).save_to(&saved));
    assert_eq!(Project::load(&saved).unwrap(), original);
    drop(h);

    // First exercise the file-reappearance guard, then repeat from a fresh saved
    // document for Apply. Every file removal follows retirement of its readers.
    for reappears in [true, false] {
        assert!(paths[1].is_file());
        std::fs::remove_file(&paths[1]).unwrap();
        let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
        h.set_size(egui::vec2(1280.0, 1000.0));
        h.run_idle();
        {
            let a = app(&mut h);
            // Test-only reopen avoids native dialogs and recent-file settings.
            a.doc = ct_app::document::Document::open(&saved).unwrap();
            a.media.reset_for(a.doc.root_project());
            a.player.reload_sources(Arc::new(a.doc.project().clone()));
            a.player.seek(Time::from_millis(1000));
            a.state.playhead = Time::from_millis(1000);
        }
        run_until(&mut h, |a| {
            a.media.get(media[0]).is_some_and(|entry| {
                entry.status == ct_app::media_library::EntryStatus::Ready
                    && entry.waveform.is_some()
            })
        });
        open_roles(&mut h, screen, camera);
        let before = app(&mut h).root_project().clone();
        assert_eq!(before, original);
        let history = app(&mut h).doc.editor.undo_id();
        let revision = app(&mut h).doc.editor.revision();
        let selection = app(&mut h).state.selection.clone();
        let playhead = app(&mut h).state.playhead;
        let settings = app(&mut h).settings.clone();
        assert!(!app(&mut h).doc.is_dirty());
        button(&mut h, "timed-layout-review");
        assert!(!app(&mut h).timed_layout_review.has_draft());
        assert!(!ct_app::timed_layout_review::can_apply(app(&mut h)));
        let fallback = ct_i18n::tr("timed-layout-review-screen-only");
        assert_eq!(fallback, "Review screen-only fallback");
        assert!(
            !h.get_by_role_and_label(Role::Button, &fallback)
                .accesskit_node()
                .is_disabled()
        );
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        button(&mut h, "timed-layout-review-screen-only");
        assert!(app(&mut h).timed_layout_review.has_draft());
        assert!(ct_app::timed_layout_review::can_apply(app(&mut h)));
        button(&mut h, "timed-layout-preview");
        run_until(&mut h, |a| a.timed_layout_review.preview_ready());
        let preview_label = ct_i18n::tr("timed-layout-preview");
        h.get_by_role_and_label(Role::Image, &preview_label)
            .scroll_to_me();
        h.run_idle();
        let rect = h.get_by_role_and_label(Role::Image, &preview_label).rect();
        assert!(rect.width() > 100.0 && rect.height() > 100.0);
        let image = h.render().unwrap();
        for x in [0.25_f32, 0.5, 0.75] {
            let pixel = image
                .get_pixel(
                    (rect.left() + rect.width() * x).floor() as u32,
                    (rect.top() + rect.height() * 0.5).floor() as u32,
                )
                .0;
            assert!(
                pixel[0] > 190 && pixel[1] < 90 && pixel[2] < 100,
                "fallback preview must show the available red screen: {pixel:?}"
            );
        }
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        assert_eq!(app(&mut h).doc.editor.revision(), revision);
        assert_eq!(app(&mut h).state.selection, selection);
        assert_eq!(app(&mut h).state.playhead, playhead);
        assert_eq!(app(&mut h).settings, settings);
        assert!(!app(&mut h).doc.is_dirty());

        if reappears {
            // The camera was missing when reviewed. Its reappearance retires
            // the exceptional permission even when the bytes match the old file.
            std::fs::write(&paths[1], &bytes[1]).unwrap();
            h.run_idle();
            assert!(app(&mut h).timed_layout_review.is_stale());
            assert!(!ct_app::timed_layout_review::can_apply(app(&mut h)));
            assert!(!ct_app::timed_layout_review::apply(app(&mut h)));
            assert!(
                h.get_by_role_and_label(Role::Button, &ct_i18n::tr("prefs-apply"))
                    .accesskit_node()
                    .is_disabled()
            );
            assert_eq!(app(&mut h).root_project(), &before);
            assert_eq!(app(&mut h).doc.editor.undo_id(), history);
            assert_eq!(app(&mut h).doc.editor.revision(), revision);
            assert!(!app(&mut h).doc.is_dirty());
            drop(h);
            continue;
        }

        screenshot(&mut h, "e21-camera-missing-screen-only-preview-en");
        button(&mut h, "prefs-apply");
        assert!(
            !app(&mut h).timed_layout_review.is_open(),
            "successful fallback closes its exceptional review"
        );
        let after = app(&mut h).root_project().clone();
        assert_ne!(after, before);
        assert_eq!(app(&mut h).doc.editor.revision(), revision + 1);
        let applied_history = app(&mut h).doc.editor.undo_id();
        assert_ne!(applied_history, history);
        let mut normalized = after.clone();
        for id in [screen, camera] {
            let old = before.timeline.clip(id).unwrap();
            let new = after.timeline.clip(id).unwrap();
            let mut sequence = old.timed_layout.as_ref().unwrap().sequence.clone();
            for segment in &mut sequence.segments {
                segment.preset = Preset::ScreenOnly;
            }
            assert_eq!(new.timed_layout.as_ref().unwrap().sequence, sequence);
            assert_eq!(new.source, old.source);
            assert_eq!(new.audio, old.audio);
            let at = normalized.timeline.find(id).unwrap();
            let clip = &mut normalized.timeline.tracks[at.track].clips[at.index];
            Channels::capture(old).write_to(clip);
            clip.timed_layout = old.timed_layout.clone();
        }
        assert_eq!(
            normalized, before,
            "only the two layout-owned channels and recipes may change"
        );
        assert_eq!(app(&mut h).state.selection, selection);
        assert_eq!(app(&mut h).state.playhead, playhead);
        assert_eq!(app(&mut h).settings, settings);
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &after);
        assert_eq!(app(&mut h).doc.editor.undo_id(), applied_history);
        let result = owned.path().join("screen-only-layout.ctproj");
        assert!(app(&mut h).save_to(&result));
        let reopened = ct_app::document::Document::open(&result).unwrap();
        assert_eq!(reopened.root_project(), &after);
        assert!(!reopened.is_dirty());
        assert!(!app(&mut h).player.is_playing());
        drop(reopened);
        drop(h);
        std::fs::write(&paths[1], &bytes[1]).unwrap();
    }
    assert_eq!(std::fs::read(&paths[0]).unwrap(), bytes[0]);
    assert_eq!(std::fs::read(&paths[1]).unwrap(), bytes[1]);
    assert_eq!(
        std::fs::metadata(&paths[0]).unwrap().modified().unwrap(),
        screen_modified
    );
    owned.close().unwrap();
}
