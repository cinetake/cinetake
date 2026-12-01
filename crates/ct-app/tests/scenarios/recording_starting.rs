//! Generated startup status only; no native window, recorder, files or devices.
use super::*;
use ct_app::ui::recorder::{Command, starting_status_panel};

#[derive(Default)]
struct State {
    height: f32,
    commands: Vec<Command>,
}

pub fn flow() {
    for (language, code) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        ct_i18n::set_language(language);
        for (name, cancelling, error) in [
            ("start", false, None),
            ("cancel", true, None),
            (
                "spawn-failed",
                false,
                Some("Generated worker startup error"),
            ),
            (
                "cancel-spawn-failed",
                true,
                Some("Generated worker startup error"),
            ),
        ] {
            for (theme, theme_code) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")]
            {
                let render_state = egui_kittest::wgpu::create_render_state(
                    egui_kittest::wgpu::default_wgpu_setup(),
                    Default::default(),
                );
                let mut h = Harness::builder()
                    // The harness adds an 8-point outer margin. Keep the actual
                    // recording bar's 430-point content width, then measure height.
                    .with_size(egui::vec2(446.0, 72.0))
                    .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                        render_state,
                    ))
                    .build_ui_state(
                        move |ui, state: &mut State| {
                            let shown = egui::CentralPanel::default()
                                .frame(
                                    egui::Frame::new()
                                        .fill(egui::Color32::from_rgb(27, 28, 34))
                                        .inner_margin(8),
                                )
                                .show(ui, |ui| starting_status_panel(ui, cancelling, error));
                            state.height =
                                (shown.inner.response.rect.height() + 16.0).ceil().max(56.0);
                            if let Some(command) = shown.inner.inner {
                                state.commands.push(command);
                            }
                        },
                        State::default(),
                    );
                ct_app::theme::apply(&h.ctx, theme);
                h.run_steps(2);
                h.set_size(egui::vec2(446.0, h.state().height + 16.0));
                h.run_steps(2);
                let status = ct_i18n::tr(if cancelling {
                    "recorder-start-canceling"
                } else {
                    "recorder-starting"
                });
                for role in [
                    egui::accesskit::Role::Label,
                    egui::accesskit::Role::ProgressIndicator,
                ] {
                    assert!(
                        h.ctx
                            .content_rect()
                            .contains_rect(h.get_by_role_and_label(role, &status).rect())
                    );
                }
                assert_eq!(
                    h.ctx.global_style().visuals.dark_mode,
                    theme == ThemeChoice::Dark,
                    "the dark recording bar must not change the editor theme"
                );
                let retry = ct_i18n::tr("recorder-start-retry");
                let cancel = ct_i18n::tr("dialog-cancel");
                assert_eq!(h.query_by_label(&retry).is_some(), error.is_some());
                assert_eq!(h.query_by_label(&cancel).is_some(), !cancelling);
                if let Some(error) = error {
                    let message = ct_i18n::tr!("recorder-start-background-failed", error = error);
                    assert!(
                        h.ctx
                            .content_rect()
                            .contains_rect(h.get_by_label(&message).rect())
                    );
                }
                let mut expected = Vec::new();
                for (available, label, command) in [
                    (error.is_some(), &retry, Command::Retry),
                    (!cancelling, &cancel, Command::Cancel),
                ] {
                    if available {
                        let button = h.get_by_role_and_label(egui::accesskit::Role::Button, label);
                        assert!(h.ctx.content_rect().contains_rect(button.rect()));
                        button.click();
                        h.run_steps(2);
                        expected.push(command);
                        assert_eq!(
                            h.state().commands,
                            expected,
                            "one dispatch per actual click"
                        );
                    }
                }
                h.run_steps(2);
                assert_eq!(
                    h.state().commands,
                    expected,
                    "idle frames must not repeat commands"
                );
                assert!(h.state().height + 16.0 <= h.ctx.content_rect().height());
                let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/ui-screens");
                std::fs::create_dir_all(&output).unwrap();
                h.render()
                    .unwrap()
                    .save(output.join(format!(
                        "phase12-recorder-starting-{name}-{code}-{theme_code}.png"
                    )))
                    .unwrap();
            }
        }
    }
    ct_i18n::set_language(Language::English);
}
