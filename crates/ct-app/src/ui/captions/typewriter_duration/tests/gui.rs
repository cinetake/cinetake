//! One real generated duration-control/history/save/canvas/frame path.
use super::*;
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use std::time::Duration;

fn click(h: &mut Harness<'_, Option<EditorApp>>, key: &str) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_steps(10);
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_steps(10);
}
fn set_ms(h: &mut Harness<'_, Option<EditorApp>>, value: f64) {
    let label = ct_i18n::tr("cap-typewriter-duration");
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_steps(10);
    let (node, tree) = h
        .get_by_role_and_label(Role::SpinButton, &label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node: node,
            target_tree: tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(value)),
        },
    ));
    h.run_steps(10);
}

#[test]
fn actual_duration_control_cancel_apply_undo_redo_reopen_and_later_reveal_pixels() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (project, id) = project();
    let render = egui_kittest::wgpu::create_render_state(
        egui_kittest::wgpu::default_wgpu_setup(),
        Default::default(),
    );
    let gpu = render.clone();
    let frame_gpu = render.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 1000.0))
        .with_pixels_per_point(1.0)
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            render,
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
                    app.state.playhead = ms(1600);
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
    click(&mut h, "cap-typewriter-duration-edit");
    set_ms(&mut h, 1200.0);
    assert_eq!(
        h.state().as_ref().unwrap().root_project(),
        &before,
        "draft only"
    );
    click(&mut h, "cap-typewriter-duration-cancel");
    assert_eq!(h.state().as_ref().unwrap().root_project(), &before);
    click(&mut h, "cap-typewriter-duration-edit");
    set_ms(&mut h, 1200.0);
    click(&mut h, "cap-typewriter-duration-apply");
    let after = h.state().as_ref().unwrap().root_project().clone();
    let mut expected = before.clone();
    expected.timeline.captions.cue_mut(id).unwrap().typewriter =
        Some(CaptionTypewriter::with_reveal_duration(ms(2000), ms(1200)).unwrap());
    assert_eq!(after, expected);
    let app = h.state_mut().as_mut().unwrap();
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &after);
    let mut preview = Vec::new();
    let mut frames = Vec::new();
    for at in [ms(1000), ms(1600), ms(2400)] {
        h.state_mut().as_mut().unwrap().state.playhead = at;
        h.run_steps(20);
        let app = h.state().as_ref().unwrap();
        let rect = app.state.canvas.last_view.shrink(8.0);
        let gpu = app.canvas_renderer.as_ref().unwrap().gpu_context();
        let pixels =
            ct_engine::export::render_frame(app.root_project(), at, [640, 360], Some(&gpu))
                .unwrap();
        frames.push(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[..3].iter().map(|&v| u64::from(v)).sum::<u64>())
                .sum::<u64>(),
        );
        let canvas = h.render().unwrap();
        let mut brightness = 0u64;
        for y in
            rect.top().ceil().max(0.0) as u32..(rect.bottom().floor() as u32).min(canvas.height())
        {
            for x in rect.left().ceil().max(0.0) as u32
                ..(rect.right().floor() as u32).min(canvas.width())
            {
                brightness += canvas.get_pixel(x, y).0[..3]
                    .iter()
                    .map(|&v| u64::from(v))
                    .sum::<u64>();
            }
        }
        preview.push(brightness);
    }
    assert!(
        frames[0] < frames[1] && frames[1] < frames[2],
        "later shared-frame reveal: {frames:?}"
    );
    assert!(
        preview[0] < preview[1] && preview[1] < preview[2],
        "later canvas reveal: {preview:?}"
    );
    let app = h.state_mut().as_mut().unwrap();
    assert_eq!(app.root_project(), &after);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("caption-reveal-duration.ctproj");
    app.doc.save_as(&path).unwrap();
    let reopened = Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), &after);
    assert_eq!(
        reopened.root_project().required_version(),
        before.required_version()
    );
    assert_eq!(
        reopened
            .root_project()
            .timeline
            .captions
            .export(CaptionFormat::WebVtt),
        before.timeline.captions.export(CaptionFormat::WebVtt)
    );
}
