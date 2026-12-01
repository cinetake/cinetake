use super::*;
use crate::EditorApp;
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, Timeline};
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};
use std::path::Path;
use std::time::Instant;

fn project(source: &Path, other: &Path) -> Project {
    let mut project = Project::default();
    project.settings.canvas = [192, 96];
    project.settings.background = [0, 0, 0, 255];
    project.timeline = Timeline::with_tracks(1);
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([0, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    for (id, path) in [(1, source), (2, other)] {
        project.media.push(MediaItem {
            id: MediaId(id),
            path: path.to_owned(),
            name: "Generated identity only".into(),
            cursor: None,
            info: MediaInfo {
                duration: Time::from_millis(2000),
                container: "generated, no decoder required".into(),
                video: Vec::new(),
                audio: Vec::new(),
                file_size: std::fs::metadata(path).unwrap().len(),
                is_still_image: false,
            },
            provenance: None,
        });
    }
    project
}

#[test]
fn all_explicit_nested_dependency_metadata_is_captured_without_sidecar_discovery() {
    let directory = tempfile::tempdir().unwrap();
    let paths: Vec<_> = (0..5)
        .map(|index| {
            let path = directory.path().join(format!("generated-{index}.bin"));
            std::fs::write(&path, [index as u8]).unwrap();
            path
        })
        .collect();
    let pin = verification::SourcePin::open(&paths[0], &AtomicBool::new(false)).unwrap();
    let mut project = project(&paths[0], &paths[1]);
    project.media[0].cursor = Some(paths[2].clone());
    let mut inner = Timeline::with_tracks(1);
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([0; 4]),
        Time::ZERO,
        None,
    );
    clip.cursor.replacement = Some(ct_model::cursor_edit::CursorReplacement::Custom {
        path: paths[3].clone(),
        hotspot: [0.0, 0.0],
    });
    clip.effects.lut = Some(ct_model::effects::LutFilter {
        path: paths[4].clone(),
        strength: 1.0,
    });
    inner.insert_clip(0, clip).unwrap();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(2000),
                Time::from_millis(1000),
                ClipSource::Group(Box::new(ct_model::Group::new(inner))),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    // This case checks metadata inventory only, not these opaque files' content.
    let dependencies = Dependencies::capture(&project, &pin).unwrap();
    assert_eq!(
        dependencies
            .files
            .iter()
            .map(|(path, _)| path.clone())
            .collect::<BTreeSet<_>>(),
        paths.iter().cloned().collect()
    );
    assert!(dependencies.current(&pin));
    std::fs::write(&paths[3], b"changed metadata length").unwrap();
    assert!(!dependencies.current(&pin));
    std::fs::remove_file(&paths[4]).unwrap();
    assert!(Dependencies::capture(&project, &pin).is_none());
    assert!(
        Dependencies::capture(&Project::default(), &pin).is_none(),
        "an unrelated source pin is not accepted"
    );
}

struct State {
    app: EditorApp,
    session: Session,
    renderer: CanvasRenderer,
    draft: Arc<Project>,
    pin: Arc<verification::SourcePin>,
}

#[test]
fn actual_silent_caption_picture_preserves_editor_and_retires_on_dependency_change() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("selected-identity.bin");
    let other = directory.path().join("other-explicit-dependency.bin");
    let bytes = b"generated source identity, no video/audio/device decoder";
    std::fs::write(&source, bytes).unwrap();
    std::fs::write(&other, b"other").unwrap();
    let pin = Arc::new(verification::SourcePin::open(&source, &AtomicBool::new(false)).unwrap());
    let original = project(&source, &other);
    let mut changed = original.clone();
    let id = changed.timeline.captions.add(
        Time::from_millis(100),
        Time::from_millis(900),
        "Draft Caption".into(),
    );
    let cue = changed.timeline.captions.cue_mut(id).unwrap();
    cue.style.text.size = 22.0;
    cue.style.text.padding = 4.0;
    cue.style.text.color = [240, 12, 34, 255];
    cue.style.margin = 6.0;
    cue.style.background = Some([12, 210, 34, 255]);
    let changed = Arc::new(changed);
    let render_state = egui_kittest::wgpu::create_render_state(
        egui_kittest::wgpu::default_wgpu_setup(),
        Default::default(),
    );
    let gpu = render_state.clone();
    let frame_gpu = render_state.clone();
    let original_for_ui = original.clone();
    let time = Time::from_millis(500) + Time(17);
    let mut h = Harness::builder()
        .with_size(vec2(640.0, 360.0))
        .with_pixels_per_point(1.0)
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            render_state,
        ))
        .build_ui_state(
            |ui, state: &mut Option<State>| {
                let state = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        crate::settings::Settings::default(),
                        None,
                        None,
                    );
                    app.doc = crate::document::Document::new(original_for_ui.clone(), None);
                    app.state.playhead = Time(37);
                    let selected = app.root_project().timeline.tracks[0].clips[0].id;
                    app.set_selection(vec![selected]);
                    State {
                        app,
                        session: Session::default(),
                        renderer: CanvasRenderer::new(gpu.clone()),
                        draft: Arc::clone(&changed),
                        pin: Arc::clone(&pin),
                    }
                });
                if ui.button("Generated draft preview").clicked() {
                    assert!(state.session.start(
                        Arc::clone(&state.draft),
                        time,
                        Arc::clone(&state.pin),
                        ui.ctx(),
                        &state.renderer,
                    ));
                }
                state.session.poll(ui.ctx());
                state.session.show(ui);
                // Explicit queue retirement avoids an unthrottled synthetic UI.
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
    h.run_steps(3);
    let before = h.state().as_ref().unwrap();
    let history = (
        before.app.doc.editor.revision(),
        before.app.doc.editor.undo_id(),
        before.app.doc.editor.redo_id(),
        before.app.doc.is_dirty(),
    );
    let selection = before.app.state.selection.clone();
    let player_time = before.app.player.position();
    let range = before.app.state.timeline.range;
    h.get_by_role_and_label(Role::Button, "Generated draft preview")
        .click();
    h.run_steps(5);
    let rect = h
        .get_by_role_and_label(Role::Image, &ct_i18n::tr(IMAGE))
        .rect();
    assert_eq!(rect.width(), 2.0 * rect.height());
    let pixels = h.render().unwrap();
    let mut red = 0;
    let mut green = 0;
    let mut black = 0;
    for y in rect.top().ceil() as u32..rect.bottom().floor() as u32 {
        for x in rect.left().ceil() as u32..rect.right().floor() as u32 {
            let [r, g, b, a] = pixels.get_pixel(x, y).0;
            red += usize::from(r > 160 && g < 100 && b < 100 && a == 255);
            green += usize::from(r < 80 && g > 150 && b < 100 && a == 255);
            black += usize::from([r, g, b, a] == [0, 0, 0, 255]);
        }
    }
    assert!(
        red > 8 && green > 50 && black > 100,
        "actual picture contains red caption glyphs and green cue background, not the editor's all-black frame"
    );
    if let Some(path) = std::env::var_os("CT_TRANSCRIPT_CAPTION_PREVIEW_SCREENSHOT") {
        let path = PathBuf::from(path);
        assert!(!path.exists(), "preserve an existing screenshot");
        assert!(
            path.parent().is_some_and(Path::is_dir),
            "Root supplies an existing owned target directory"
        );
        pixels.save(path).unwrap();
    }
    let ctx = h.ctx.clone();
    let state = h.state_mut().as_mut().unwrap();
    assert!(state.session.visible() && state.session.busy());
    let surface = state.session.active.as_ref().unwrap();
    assert_eq!(surface.time, time);
    assert_eq!(surface.player.as_ref().unwrap().position(), time);
    assert!(!surface.player.as_ref().unwrap().is_playing());
    assert!(
        !state.session.start(
            Arc::clone(&state.draft),
            time,
            Arc::clone(&state.pin),
            &ctx,
            &state.renderer,
        ),
        "a busy preview cannot be replaced"
    );
    state.session.stop();
    assert!(!state.session.visible());
    assert!(
        state.session.busy(),
        "retirement stays owned until poll observes Join"
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    while state.session.busy() {
        state.session.poll(&ctx);
        assert!(
            Instant::now() < deadline,
            "generated silent preview must retire"
        );
        std::thread::yield_now();
    }
    assert!(state.session.start(
        Arc::clone(&state.draft),
        time,
        Arc::clone(&state.pin),
        &ctx,
        &state.renderer,
    ));
    std::fs::write(&other, b"other explicit dependency changed length").unwrap();
    state.session.poll(&ctx);
    assert!(!state.session.visible());
    assert_eq!(state.session.error(), Some(UNAVAILABLE));
    let deadline = Instant::now() + Duration::from_secs(15);
    while state.session.busy() {
        state.session.poll(&ctx);
        assert!(Instant::now() < deadline, "stale preview must retire");
        std::thread::yield_now();
    }
    assert_eq!(state.app.root_project(), &original);
    assert_eq!(
        (
            state.app.doc.editor.revision(),
            state.app.doc.editor.undo_id(),
            state.app.doc.editor.redo_id(),
            state.app.doc.is_dirty()
        ),
        history,
    );
    assert_eq!(state.app.state.selection, selection);
    assert_eq!(state.app.state.playhead, Time(37));
    assert_eq!(state.app.state.timeline.range, range);
    assert_eq!(state.app.player.position(), player_time);
    assert!(!state.app.player.is_playing());
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
}
