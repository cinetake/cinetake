//! Real notice content, without an EditorApp, output device or native hooks.
//! Starting-to-failure ownership/restoration is exercised by separate unit tests.

use super::*;

pub fn flow() {
    for (language, code) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        ct_i18n::set_language(language);
        for (name, key, has_code) in [
            ("mouse", "recorder-hook-mouse-failed", true),
            ("keyboard", "recorder-hook-keyboard-failed", true),
            ("worker", "recorder-hook-worker-stopped", false),
        ] {
            let error = if has_code {
                ct_i18n::tr!(key, code = "1404")
            } else {
                ct_i18n::tr(key)
            };
            let message = ct_i18n::tr!("recorder-failed", error = error);
            for (theme, theme_code) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")]
            {
                let render_state = egui_kittest::wgpu::create_render_state(
                    egui_kittest::wgpu::default_wgpu_setup(),
                    Default::default(),
                );
                let text = message.clone();
                let mut h = Harness::builder()
                    .with_size(egui::vec2(960.0, 180.0))
                    .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                        render_state,
                    ))
                    .build_ui_state(
                        move |ui, bounds: &mut egui::Rect| {
                            *bounds = ct_app::ui::dialogs::notice_content(ui, &text, true)
                                .response
                                .rect;
                        },
                        egui::Rect::NOTHING,
                    );
                ct_app::theme::apply(&h.ctx, theme);
                h.run_steps(2);
                assert!(h.ctx.content_rect().contains_rect(*h.state()));
                let label = h.get_by_role_and_label(egui::accesskit::Role::Label, &message);
                assert!(h.ctx.content_rect().contains_rect(label.rect()));
                if has_code {
                    assert!(message.contains("1404"));
                    assert!(!message.contains("1,404") && !message.contains("1.404"));
                }
                let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/ui-screens");
                std::fs::create_dir_all(&output).unwrap();
                h.render()
                    .unwrap()
                    .save(output.join(format!(
                        "phase12-hook-notice-{name}-{code}-{theme_code}.png"
                    )))
                    .unwrap();
            }
        }
    }
    ct_i18n::set_language(Language::English);
}
