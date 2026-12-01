//! Strong draft custody plus the existing genuine local Preview/Apply path.
use super::*;
use crate::document::Document;
use ct_model::{FrameRate, Group, MediaId, MediaItem, Time, Timeline};
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use std::time::{Duration, Instant};

fn effect(expression: &str) -> CustomColorEffect {
    CustomColorPackage::parse(
        &serde_json::to_vec(&serde_json::json!({
            "version":1,"profile":"clip-color-v1","name":"Generated retained approved effect",
            "author":"Generated fixture","license":"Generated declaration only",
            "expression":expression,"parameters":[],"required_capabilities":["clip-color"]
        }))
        .unwrap(),
    )
    .unwrap()
    .defaults()
}
fn metadata() -> (Context, EditorApp, ClipId) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Media {
                    media: MediaId(901),
                    video_stream: Some(3),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    app.set_selection(vec![id]);
    app.state.playhead = Time(17);
    app.player.seek(Time(17));
    app.state.timeline.range = Some((Time(7), Time(23)));
    (ctx, app, id)
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool, u64) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
        app.doc.editor.identity_epoch(),
    )
}
fn manual(app: &EditorApp, id: ClipId) -> Draft {
    Draft {
        stamp: Stamp::capture(app, id),
        origin: None,
        effect: Some(effect("rgb")),
        preview: None,
        request: None,
        audio_status: None,
        cursor: None,
        error: None,
    }
}

#[test]
fn review_bridge_opens_retained_data_without_editing_and_revokes_only_exact_arc_origin() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (_ctx, mut app, id) = metadata();
    let before = app.root_project().clone();
    let h = history(&app);
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.player.position(),
        app.state.timeline.range,
        app.doc.editor.path().to_vec(),
    );
    let retained = effect("vec3f(1.0) - rgb");
    let handle = open_review(&mut app, id, retained.clone()).unwrap();
    assert!(is_review_current(&app, &handle));
    let draft = app.custom_color.draft.as_ref().unwrap();
    assert_eq!(draft.effect, Some(retained));
    assert!(draft.preview.is_none() && draft.request.is_none() && draft.error.is_none());
    assert!(
        !draft.can_apply(&app),
        "opening never fabricates the compulsory enabled-effect Preview"
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.player.position(),
            app.state.timeline.range,
            app.doc.editor.path().to_vec()
        ),
        ui
    );
    assert_eq!(
        open_review(&mut app, id, effect("rgb")).err(),
        Some(ReviewError::Busy)
    );
    assert!(is_review_current(&app, &handle));
    let cloned = handle.clone();
    assert!(revoke_if_owned(&mut app, &cloned));
    assert!(!app.custom_color.is_open());
    assert!(!revoke_if_owned(&mut app, &handle));
    let later = open_review(&mut app, id, effect("rgb")).unwrap();
    assert!(!revoke_if_owned(&mut app, &handle));
    assert!(is_review_current(&app, &later));
    selection_changed(&mut app);
    app.custom_color.draft = Some(manual(&app, id));
    assert!(!is_review_current(&app, &later));
    assert!(!revoke_if_owned(&mut app, &later));
    assert!(app.custom_color.is_open());
    assert!(app.custom_color.draft.as_ref().unwrap().origin.is_none());
    // Ordinary human disable/remove admission remains its existing UI policy.
    app.custom_color
        .draft
        .as_mut()
        .unwrap()
        .effect
        .as_mut()
        .unwrap()
        .enabled = false;
    assert!(app.custom_color.draft.as_ref().unwrap().can_apply(&app));
    selection_changed(&mut app);
    let obsolete = open_review(&mut app, id, effect("rgb")).unwrap();
    let old_owner = app.doc.editor.owner();
    let old_revision = app.doc.editor.revision();
    let old_epoch = app.doc.editor.identity_epoch();
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(app.doc.editor.revision(), old_revision);
    assert_eq!(app.doc.editor.identity_epoch(), old_epoch);
    assert_ne!(app.doc.editor.owner(), old_owner);
    assert!(
        !is_review_current(&app, &obsolete),
        "reused numeric counters are not an editor owner"
    );
    assert!(
        revoke_if_owned(&mut app, &obsolete),
        "an exact obsolete origin can still retire"
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
}

#[test]
fn review_bridge_refuses_disabled_invalid_targets_locks_live_pending_and_failed_preview_without_history()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reason in 0..10 {
        let (_ctx, mut app, id) = metadata();
        let mut input = effect("rgb");
        let expected = match reason {
            0 => {
                app.state.selection.clear();
                ReviewError::InvalidTarget
            }
            1 => {
                app.doc.editor.apply_root_untracked(|p| {
                    p.timeline.add_track(1);
                    let mut duplicate = p.timeline.tracks[0].clips[0].clone();
                    duplicate.id = id;
                    p.timeline.tracks[1].clips.push(duplicate);
                });
                ReviewError::InvalidTarget
            }
            2 => {
                app.doc
                    .editor
                    .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
                ReviewError::Locked
            }
            3 => {
                app.doc.editor.apply_root_untracked(|p| {
                    p.timeline.tracks[0].clips[0].source = ClipSource::Color([255; 4])
                });
                ReviewError::InvalidTarget
            }
            4 => {
                app.doc.editor.apply_root_untracked(|p| {
                    p.timeline.tracks[0].clips[0].source = ClipSource::Media {
                        media: MediaId(901),
                        video_stream: None,
                        audio_stream: Some(3),
                    }
                });
                ReviewError::InvalidTarget
            }
            5 => {
                app.doc.editor.apply_root_untracked(|p| {
                    p.timeline.tracks[0].clips[0].speed = ct_model::Speed::STILL
                });
                ReviewError::InvalidTarget
            }
            6 => {
                app.state.pending = Some(crate::app::Pending::Quit);
                ReviewError::Busy
            }
            7 => {
                let undo_id = app.doc.editor.undo_id();
                app.reopen_live_edit(undo_id, "Unfinished human gesture");
                ReviewError::Busy
            }
            8 => {
                input.enabled = false;
                ReviewError::InvalidEffect
            }
            9 => {
                input.values.push(0.0);
                ReviewError::InvalidEffect
            }
            _ => unreachable!(),
        };
        let before = app.root_project().clone();
        let h = history(&app);
        let live = app.has_open_live_edit();
        assert_eq!(
            open_review(&mut app, id, input).err(),
            Some(expected),
            "guard{reason}"
        );
        assert!(!app.custom_color.is_open());
        assert_eq!(app.root_project(), &before);
        assert_eq!(history(&app), h);
        assert_eq!(app.has_open_live_edit(), live);
    }
    let (ctx, mut app, id) = metadata();
    let child = app.root_project().timeline.clone();
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline = Timeline::with_tracks(1);
        p.timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )
            .unwrap();
    });
    let group = app.root_project().timeline.tracks[0].clips[0].id;
    assert!(app.doc.editor.focus(vec![group]));
    app.state.selection = vec![id];
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    assert_eq!(
        open_review(&mut app, id, effect("rgb")).err(),
        Some(ReviewError::Locked)
    );
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = false);
    let handle = open_review(&mut app, id, effect("rgb")).unwrap();
    let before = app.root_project().clone();
    let h = history(&app);
    let mut draft = app.custom_color.draft.take().unwrap();
    draft.request_preview(&mut app);
    draft.update_preview(&mut app, &ctx);
    assert!(draft.error.is_some() && draft.preview.is_none());
    assert!(!draft.can_apply(&app));
    app.custom_color.draft = Some(draft);
    assert!(is_review_current(&app, &handle));
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    assert!(revoke_if_owned(&mut app, &handle));
}

fn generated_video(path: &Path) -> ct_model::MediaInfo {
    let mut writer = ct_media::MediaWriter::create_with_options(
        path,
        Some(&ct_media::VideoSettings {
            encoder: "ffv1".into(),
            width: 64,
            height: 48,
            frame_rate: FrameRate::FPS_30,
            rate: ct_media::RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        }),
        None,
        &[],
        None,
        &ct_media::WriterOptions {
            preserve_alpha: true,
            ..Default::default()
        },
    )
    .unwrap();
    for _ in 0..30 {
        writer
            .write_video(&[230, 40, 60, 255].repeat(64 * 48), 64, 48)
            .unwrap();
    }
    writer.finish().unwrap();
    // The literal RGB inversion oracle requires RGBA-preserving FFV1, rather
    // than the writer's ordinary YUV conversion. Qualify all source frames first.
    let info = ct_media::probe(path).unwrap();
    let mut decoder = ct_media::VideoDecoder::open(path, Some(info.video[0].index)).unwrap();
    let mut frames = 0;
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!([frame.width, frame.height], [64, 48]);
        assert_eq!(frame.rgba, [230, 40, 60, 255].repeat(64 * 48));
        frames += 1;
    }
    assert_eq!(frames, 30);
    info
}
fn wait(h: &mut Harness<'_, Option<EditorApp>>, mut ready: impl FnMut(&EditorApp) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        h.run_steps(1);
        if ready(h.state().as_ref().unwrap()) {
            h.run_steps(1);
            return;
        }
        assert!(
            Instant::now() < deadline,
            "generated genuine review preview must settle"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn bridge_review_requires_genuine_preview_then_local_apply_one_undo_and_failed_shader_refusal() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("generated-review.mkv");
    let info = generated_video(&path);
    let mut original = Project::default();
    original.timeline = Timeline::with_tracks(1);
    original.settings.canvas = [64, 48];
    let stream = info.video[0].index;
    original.media.push(MediaItem {
        id: MediaId(1),
        path,
        name: "Generated moving review picture".into(),
        info,
        cursor: None,
        provenance: None,
    });
    let id = original
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(stream),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
    let render_state = egui_kittest::wgpu::create_render_state(
        egui_kittest::wgpu::default_wgpu_setup(),
        Default::default(),
    );
    let gpu = render_state.clone();
    let frame_gpu = render_state.clone();
    let for_ui = original.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 1000.0))
        .with_pixels_per_point(1.0)
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            render_state,
        ))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        crate::app::tests::settings(),
                        None,
                        Some(gpu.clone()),
                    );
                    app.doc = Document::new(for_ui.clone(), None);
                    app.media.reset_for(app.doc.root_project());
                    app.player.set_project(Arc::new(for_ui.clone()));
                    app.set_selection(vec![id]);
                    app.state.playhead = Time::from_millis(500);
                    app.player.seek(Time::from_millis(500));
                    app
                });
                app.show(ui);
                let submitted = frame_gpu.queue.submit(std::iter::empty());
                frame_gpu
                    .device
                    .poll(eframe::egui_wgpu::wgpu::PollType::Wait {
                        submission_index: Some(submitted),
                        timeout: Some(Duration::from_secs(10)),
                    })
                    .unwrap();
            },
            None,
        );
    wait(&mut h, |app| {
        !app.player.is_playing()
            && app.player.position() == Time::from_millis(500)
            && app.player.frame(id).is_some()
            && app.player.frames_ready()
    });
    let h_before = history(h.state().as_ref().unwrap());
    let ui = (
        h.state().as_ref().unwrap().state.selection.clone(),
        h.state().as_ref().unwrap().state.playhead,
        h.state().as_ref().unwrap().player.position(),
    );
    let approved = effect("vec3f(1.0) - rgb");
    let handle = open_review(h.state_mut().as_mut().unwrap(), id, approved.clone()).unwrap();
    h.run_steps(2);
    let apply = ct_i18n::tr("prefs-apply");
    let preview = ct_i18n::tr("custom-color-preview");
    assert!(
        h.get_by_role_and_label(Role::Button, &apply)
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(history(h.state().as_ref().unwrap()), h_before);
    assert_eq!(h.state().as_ref().unwrap().root_project(), &original);
    h.get_by_role_and_label(Role::Button, &preview).click();
    wait(&mut h, |app| {
        app.custom_color
            .draft
            .as_ref()
            .is_some_and(|draft| draft.preview.is_some() && draft.error.is_none())
    });
    let image = h.get_by_role_and_label(Role::Image, &preview).rect();
    let capture = h.render().unwrap();
    let center = image.center();
    assert_eq!(
        capture.get_pixel(center.x as u32, center.y as u32).0,
        [25, 215, 195, 255]
    );
    assert_eq!(h.state().as_ref().unwrap().root_project(), &original);
    assert_eq!(history(h.state().as_ref().unwrap()), h_before);
    assert!(is_review_current(h.state().as_ref().unwrap(), &handle));
    h.get_by_role_and_label(Role::Button, &apply).click();
    h.run_steps(2);
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].effects.custom_color = Some(approved);
    assert_eq!(h.state().as_ref().unwrap().root_project(), &expected);
    assert!(!h.state().as_ref().unwrap().custom_color.is_open());
    assert!(!is_review_current(h.state().as_ref().unwrap(), &handle));
    assert!(!revoke_if_owned(h.state_mut().as_mut().unwrap(), &handle));
    let saved = directory.path().join("human-applied-review.ctproj");
    h.state_mut().as_mut().unwrap().doc.save_as(&saved).unwrap();
    let reopened = Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert!(h.state().as_ref().unwrap().doc.editor.can_undo());
    h.state_mut()
        .as_mut()
        .unwrap()
        .state
        .run(crate::actions::Action::Undo);
    h.run_steps(2);
    assert_eq!(h.state().as_ref().unwrap().root_project(), &original);
    assert!(!h.state().as_ref().unwrap().doc.editor.can_undo());
    assert_eq!(
        (
            h.state().as_ref().unwrap().state.selection.clone(),
            h.state().as_ref().unwrap().state.playhead,
            h.state().as_ref().unwrap().player.position()
        ),
        ui
    );
    wait(&mut h, |app| {
        !app.player.is_playing()
            && app.player.position() == Time::from_millis(500)
            && app.player.frame(id).is_some()
            && app.player.frames_ready()
    });
    let failed = open_review(h.state_mut().as_mut().unwrap(), id, effect("vec3f(10.0)")).unwrap();
    h.run_steps(2);
    let before = history(h.state().as_ref().unwrap());
    h.get_by_role_and_label(Role::Button, &preview).click();
    wait(&mut h, |app| {
        app.custom_color
            .draft
            .as_ref()
            .is_some_and(|draft| draft.error.is_some())
    });
    assert!(
        h.state()
            .as_ref()
            .unwrap()
            .custom_color
            .draft
            .as_ref()
            .unwrap()
            .preview
            .is_some(),
        "failed shader came from a genuine GPU preview attempt"
    );
    assert!(
        h.get_by_role_and_label(Role::Button, &apply)
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(h.state().as_ref().unwrap().root_project(), &original);
    assert_eq!(history(h.state().as_ref().unwrap()), before);
    assert!(revoke_if_owned(h.state_mut().as_mut().unwrap(), &failed));
    drop(h);
}
