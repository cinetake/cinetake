//! The actual replacement commit must reload accepted bytes even for an equal model.
use super::*;
use ct_engine::audio_analysis::AnalysisKey;
use std::sync::Arc;

pub(crate) mod fixture;

fn check_replacement(confirmed: bool) {
    let fixture = fixture::Fixture::new();
    fixture.write(0.125);
    let project = fixture.project();
    let key = AnalysisKey::of(&project, &project.timeline.tracks[0].clips[0]).unwrap();
    let ctx = Context::default();
    let mut app =
        EditorApp::new_with_audio(&ctx, crate::app::tests::settings(), None, None, || None);
    app.doc = crate::document::Document::new(project.clone(), None);
    app.player.set_project(Arc::new(project));
    app.sync_composition_levels();
    app.media.reset_for(app.doc.root_project());
    let old_waveform = wait_waveform(&mut app, &ctx);
    let before_assets = app.media.get(MediaId(1)).unwrap().generation();
    assert!(app.composition_levels.is_active());
    let before_stamp = app.composition_levels.stamp();
    let previous = app.player.audio_analysis().clone();
    assert_eq!(previous.get_blocking(&key).peak, 0.125);
    // Initial waveform publication and the blocking measurement have closed
    // their readers. There is no playback device or level-rendering demand,
    // so no fixture reader races this intentional rewrite.
    fixture.write(-0.03125);
    fixture.assert_new_bytes();
    let fresh_waveform = ct_media::waveform(
        &fixture.path,
        Some(0),
        100,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    assert_ne!(
        *old_waveform, fresh_waveform,
        "the generated asset changes too"
    );
    let info = ct_media::probe(&fixture.path).unwrap();
    let original = app.root_project().media(MediaId(1)).unwrap().clone();
    assert_eq!(
        info, original.info,
        "the new bytes have identical probe metadata"
    );
    let before = app.root_project().clone();
    let before_json = before.to_json(None).unwrap();
    let before_history = (
        app.doc.editor.undo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
    );
    app.state.media_replace.dialog = Some(Replacement {
        original,
        path: fixture.path.clone(),
        result: None,
        ready: Some(Prepared {
            info,
            source: SourceSnapshot::capture(&fixture.path).unwrap(),
            adjacent: None,
        }),
        cursor: confirmed.then_some(CursorChoice::Keep),
        error: None,
    });
    commit(&mut app);
    let after_assets = app.media.get(MediaId(1)).unwrap().generation();
    let asset_was_cleared = app.media.get(MediaId(1)).unwrap().waveform.is_none();
    let displayed_waveform = wait_waveform(&mut app, &ctx);
    let after = app.root_project().clone();
    let after_json = after.to_json(None).unwrap();
    let after_history = (
        app.doc.editor.undo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
    );
    let after_stamp = app.composition_levels.stamp();
    let selected_peak = app.player.audio_analysis().get_blocking(&key).peak;
    let previous_peak = previous.get(&key).unwrap().peak;
    let notice = app.state.notice.clone();
    drop(app);

    assert_eq!(
        after, before,
        "same-path replacement must stay a model no-op"
    );
    assert_eq!(
        after_json, before_json,
        "serialized project bytes must remain identical"
    );
    assert_eq!(
        after_history, before_history,
        "runtime reload is not a history edit"
    );
    assert_eq!(
        previous_peak, 0.125,
        "the previous cache remains owned by its old snapshot"
    );
    if confirmed {
        assert_ne!(
            after_assets, before_assets,
            "accepted bytes retire the old media generation"
        );
        assert!(
            asset_was_cleared,
            "old waveform is unavailable until its replacement is published"
        );
        assert_eq!(*displayed_waveform, fresh_waveform);
        assert_eq!(
            selected_peak, 0.03125,
            "confirmed equal-model commit selects current source measurements"
        );
        assert_ne!(
            after_stamp, before_stamp,
            "existing level preview is explicitly refreshed"
        );
        let notice = notice.expect("accepted replacement reports its existing completion notice");
        assert!(!notice.is_error);
        assert_eq!(notice.text, ct_i18n::tr("replace-complete"));
    } else {
        assert_eq!(after_assets, before_assets);
        assert!(!asset_was_cleared);
        assert_eq!(*displayed_waveform, *old_waveform);
        assert_eq!(
            selected_peak, 0.125,
            "unconfirmed replacement cannot reload sources"
        );
        assert_eq!(after_stamp, before_stamp);
        assert!(notice.is_none());
    }
}

#[test]
fn relinking_a_restored_mask_refreshes_cached_preview_pixels_to_match_export() {
    use ct_model::{
        Clip, ClipSource, Project, Time,
        matte::{Matte, MatteMode, MatteSource},
    };
    use ct_render::{Compositor, RenderTarget, headless_device};
    use std::time::{Duration, Instant};

    let cwd = std::env::current_dir().unwrap();
    let dir = tempfile::tempdir_in(&cwd).unwrap();
    let seed = dir.path().join("white.png");
    let restored = dir.path().join("restored.png");
    image::RgbaImage::from_pixel(16, 16, image::Rgba([255; 4]))
        .save(&seed)
        .unwrap();
    let mut project = Project::default();
    project.settings.canvas = [16, 16];
    let id = project.new_media_id();
    project.media.push(MediaItem {
        id,
        path: restored.clone(),
        name: "restored.png".into(),
        info: ct_media::probe(&seed).unwrap(),
        cursor: None,
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(id),
        mode: MatteMode::Luma,
    });
    project.timeline.insert_clip(0, clip).unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.load_document(crate::document::Document::new(project, None));
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [16, 16]);
    let mut preview = |app: &mut EditorApp| {
        let scene = ct_engine::composition::build_scene(
            app.doc.project(),
            Time::ZERO,
            1.0,
            &mut app.scene_cache,
            |_| None,
        );
        renderer.render(&scene, &target);
        target.read_rgba(&gpu.device, &gpu.queue)
    };
    assert_eq!(&preview(&mut app)[..4], &[0, 0, 0, 255]);
    std::fs::copy(&seed, &restored).unwrap();
    begin(
        &ctx,
        &mut app,
        id,
        restored.strip_prefix(&cwd).unwrap().into(),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.state.media_replace.is_busy() {
        assert!(Instant::now() < deadline);
        update(&mut app);
        std::thread::sleep(Duration::from_millis(2));
    }
    app.state.media_replace.dialog.as_mut().unwrap().cursor = Some(CursorChoice::Remove);
    commit(&mut app);
    let displayed = preview(&mut app);
    let saved = dir.path().join("saved.ctproj");
    app.doc.save_as(&saved).unwrap();
    let reopened = Project::load(&saved).unwrap();
    assert_eq!(reopened.media[0].path, restored);
    let exported =
        ct_engine::export::render_frame(&reopened, Time::ZERO, [16, 16], Some(&gpu)).unwrap();
    assert_eq!(&exported[..4], &[255, 0, 0, 255]);
    assert_eq!(displayed, exported);
    while app.media.is_busy() {
        assert!(Instant::now() < deadline);
        app.media.poll(&ctx);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn confirmed_equal_model_replacement_selects_new_source_analysis_without_history_edit() {
    check_replacement(true);
}

#[test]
fn unconfirmed_replacement_preserves_selected_source_analysis_and_level_identity() {
    check_replacement(false);
}

fn wait_waveform(app: &mut EditorApp, ctx: &Context) -> Arc<ct_media::Waveform> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        app.media.poll(ctx);
        if let Some(waveform) = app
            .media
            .get(MediaId(1))
            .and_then(|entry| entry.waveform.clone())
        {
            return waveform;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "owned generated waveform did not complete"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
