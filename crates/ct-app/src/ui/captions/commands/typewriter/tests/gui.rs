//! One actual generated UI/canvas/frame/history/save route; no capture or model.
use super::*;
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use std::time::Duration;

#[test]
fn actual_typewriter_toggle_keeps_fade_and_renders_then_undo_redo_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (project, id) = project();
    let render_state = egui_kittest::wgpu::create_render_state(
        egui_kittest::wgpu::default_wgpu_setup(),
        Default::default(),
    );
    let gpu = render_state.clone();
    let frame_gpu = render_state.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 1000.0))
        .with_pixels_per_point(1.0)
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            render_state,
        ))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        crate::app::tests::settings(),
                        None,
                        Some(gpu.clone()),
                    );
                    app.doc = Document::new(project.clone(), None);
                    captions::select(&mut app, Some(id));
                    app.state.active_tool = crate::ui::tools::Tool::Captions;
                    app.settings.show_tools = true;
                    app.state.playhead = ms(1200);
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
    h.run_steps(20);
    let before = h.state().as_ref().unwrap().root_project().clone();
    let label = ct_i18n::tr("cap-typewriter");
    h.get_by_role_and_label(Role::CheckBox, &label)
        .scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::CheckBox, &label).click();
    h.run_steps(20);
    let after = h.state().as_ref().unwrap().root_project().clone();
    let mut expected = before.clone();
    expected.timeline.captions.cue_mut(id).unwrap().typewriter =
        Some(CaptionTypewriter::preset(ms(2000)));
    assert_eq!(
        after, expected,
        "the actual toggle changes only the visual-reveal channel"
    );
    h.get_by_label(&ct_i18n::tr("cap-typewriter-help"));
    h.get_by_role_and_label(Role::ComboBox, &ct_i18n::tr("cap-animation"));

    let mut preview_levels = Vec::new();
    let mut frame_levels = Vec::new();
    for at in [ms(1000), ms(1200), ms(1500)] {
        h.state_mut().as_mut().unwrap().state.playhead = at;
        h.run_steps(20);
        let rect = h
            .state()
            .as_ref()
            .unwrap()
            .state
            .canvas
            .last_view
            .shrink(8.0);
        assert!(rect.width() > 100.0 && rect.height() > 100.0);
        let image = h.render().unwrap();
        let mut brightness = 0_u64;
        for y in
            rect.top().ceil().max(0.0) as u32..(rect.bottom().floor() as u32).min(image.height())
        {
            for x in
                rect.left().ceil().max(0.0) as u32..(rect.right().floor() as u32).min(image.width())
            {
                brightness += image.get_pixel(x, y).0[..3]
                    .iter()
                    .map(|&v| u64::from(v))
                    .sum::<u64>();
            }
        }
        preview_levels.push(brightness);
        let app = h.state().as_ref().unwrap();
        let gpu = app.canvas_renderer.as_ref().unwrap().gpu_context();
        let pixels =
            ct_engine::export::render_frame(app.root_project(), at, [640, 360], Some(&gpu))
                .unwrap();
        assert_eq!(pixels.len(), 640 * 360 * 4);
        frame_levels.push(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[..3].iter().map(|&v| u64::from(v)).sum::<u64>())
                .sum::<u64>(),
        );
    }
    assert!(
        preview_levels[0] < preview_levels[1] && preview_levels[1] < preview_levels[2],
        "actual canvas reveal: {preview_levels:?}"
    );
    assert!(
        frame_levels[0] < frame_levels[1] && frame_levels[1] < frame_levels[2],
        "shared frame-export reveal: {frame_levels:?}"
    );
    let app = h.state_mut().as_mut().unwrap();
    assert_eq!(app.root_project(), &after);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo(), "one toggle, one Undo");
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &after);
    // The existing numeric Start editor keeps both visual channels in the
    // original phase; it must not restart Typewriter when trimming the cue.
    h.run_steps(20);
    let start_label = ct_i18n::tr("cap-start");
    h.get_by_role_and_label(Role::SpinButton, &start_label)
        .scroll_to_me();
    h.run_steps(20);
    let (node, tree) = h
        .get_by_role_and_label(Role::SpinButton, &start_label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::SetValue,
            target_tree: tree,
            target_node: node,
            data: Some(egui::accesskit::ActionData::NumericValue(1.1)),
        },
    ));
    h.run_steps(3);
    let app = h.state_mut().as_mut().unwrap();
    app.finish_live_edit();
    let trimmed = app.project().timeline.captions.cue(id).unwrap();
    let original = after.timeline.captions.cue(id).unwrap();
    assert!(trimmed.start > original.start);
    let local = trimmed.start - original.start;
    assert_eq!(
        trimmed.typewriter.as_ref().unwrap().progress_at(Time::ZERO),
        original.typewriter.as_ref().unwrap().progress_at(local)
    );
    assert_eq!(
        trimmed.fade.as_ref().unwrap().opacity_at(Time::ZERO),
        original.fade.as_ref().unwrap().opacity_at(local)
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &after);
    let directory = tempfile::tempdir().unwrap();
    let saved = directory.path().join("caption-typewriter.ctproj");
    app.doc.save_as(&saved).unwrap();
    let reopened = Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &after);
    assert_eq!(
        reopened
            .root_project()
            .timeline
            .captions
            .export(CaptionFormat::WebVtt),
        ORIGINAL
    );
}
