//! Generated UI only; no recorder, input hooks, device enumeration or native window.
use super::*;

pub fn flow() {
    for (language, code) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        ct_i18n::set_language(language);
        for (name, discarding, error) in [
            ("stop", false, None),
            ("discard", true, None),
            ("retry", false, Some("Generated worker startup error")),
        ] {
            for (theme, theme_code) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")]
            {
                let render_state = egui_kittest::wgpu::create_render_state(
                    egui_kittest::wgpu::default_wgpu_setup(),
                    Default::default(),
                );
                let mut h = Harness::builder()
                    // build_ui_state wraps its content in an 8-point outer margin.
                    // Preserve the production bar's 430-point content width.
                    .with_size(egui::vec2(446.0, 72.0))
                    .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                        render_state,
                    ))
                    .build_ui_state(
                        move |ui, state: &mut (f32, usize)| {
                            let shown = egui::CentralPanel::default()
                                .frame(
                                    egui::Frame::new()
                                        .fill(egui::Color32::from_rgb(27, 28, 34))
                                        .inner_margin(8),
                                )
                                .show(ui, |ui| {
                                    ct_app::ui::recorder::finishing_status_panel(
                                        ui, discarding, error,
                                    )
                                });
                            state.0 = (shown.inner.response.rect.height() + 16.0).ceil().max(56.0);
                            state.1 += usize::from(shown.inner.inner);
                        },
                        (56.0, 0),
                    );
                ct_app::theme::apply(&h.ctx, theme);
                // Apply the measured native viewport request; do not enlarge test limits.
                h.run_steps(2);
                h.set_size(egui::vec2(446.0, h.state().0 + 16.0));
                h.run_steps(2);
                let text = ct_i18n::tr(if discarding {
                    "recorder-discarding"
                } else {
                    "recorder-finishing"
                });
                assert!(
                    h.ctx
                        .viewport_rect()
                        .contains_rect(h.get_by_label(&text).rect())
                );
                if error.is_some() {
                    let retry_label = ct_i18n::tr("recorder-finalizer-retry");
                    let retry =
                        h.get_by_role_and_label(egui::accesskit::Role::Button, &retry_label);
                    assert!(h.ctx.content_rect().contains_rect(retry.rect()));
                    retry.click();
                    h.run_steps(2);
                    assert_eq!(
                        h.state().1,
                        1,
                        "the accessible retry action dispatches once"
                    );
                }
                let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/ui-screens");
                assert!(h.state().0 + 16.0 <= h.ctx.content_rect().height());
                std::fs::create_dir_all(&output).unwrap();
                h.render()
                    .unwrap()
                    .save(output.join(format!(
                        "phase12-recorder-finishing-{name}-{code}-{theme_code}.png"
                    )))
                    .unwrap();
            }
        }
    }
    ct_i18n::set_language(Language::English);
}

fn preview_frame(handle: usize, title: &str) -> ct_capture::win::WindowFrame {
    ct_capture::win::WindowFrame {
        window: ct_capture::win::WindowInfo {
            handle,
            title: title.into(),
            process: "fixture.exe".into(),
        },
        origin: [120, 80],
        size: [800, 600],
    }
}

fn open_picker(h: &mut Harness<'static, Option<EditorApp>>) {
    h.get_by_role_and_label(
        egui::accesskit::Role::Button,
        &ct_i18n::tr("recorder-on-desktop"),
    )
    .click();
    h.run_idle();
    assert!(app(h).state.recorder_region.is_open());
    h.hover_at(egui::pos2(360.0, 320.0));
    h.run_idle();
}

pub fn source_gallery_flow() {
    use ct_app::settings::{RecordingDefaults, RecordingSource};
    use ct_app::ui::{recorder::RecorderDialog, recorder_webcam::WebcamSetup};
    use ct_capture::win::MonitorInfo;
    for (language, code, theme) in [
        (Language::German, "de", ThemeChoice::Dark),
        (Language::English, "en", ThemeChoice::Light),
        (Language::Russian, "ru", ThemeChoice::Dark),
    ] {
        let mut h = harness(language, theme);
        h.run_idle();
        let defaults = RecordingDefaults {
            source: RecordingSource::Window,
            microphone: false,
            system_audio: false,
            camera: false,
            ..Default::default()
        };
        let monitors = [1, 3]
            .into_iter()
            .map(|index| MonitorInfo {
                index,
                device: format!("display{index}"),
                name: "Fixture".into(),
                width: 1920,
                height: 1080,
                origin: [0, 0],
            })
            .collect();
        let mut dialog = RecorderDialog::from_devices(
            &defaults,
            monitors,
            Vec::new(),
            Vec::new(),
            WebcamSetup::from_devices(&defaults, Vec::new()),
        );
        dialog.set_window_preview(vec![
            preview_frame(101, "Owner"),
            preview_frame(202, "Editor"),
            preview_frame(203, "Browser"),
            preview_frame(204, "Calendar"),
            preview_frame(
                205,
                "A long title that must be truncated without expanding the source chooser",
            ),
            preview_frame(206, "Library"),
            preview_frame(207, "Notes"),
            preview_frame(208, "Timeline"),
        ]);
        app(&mut h).window_handle = Some(101);
        app(&mut h).state.recorder_dialog = Some(dialog);
        h.run_idle();
        let button = egui::accesskit::Role::Button;
        let pick = ct_i18n::tr("recorder-pick-window");
        let apply = ct_i18n::tr("prefs-apply");
        let audio = ct_i18n::tr("recorder-system-audio");
        h.get_by_role_and_label(button, &pick).click();
        h.run_idle();
        assert!(h.query_by_label("Owner").is_none());
        assert!(
            h.get_by_role_and_label(button, &apply)
                .accesskit_node()
                .is_disabled()
        );
        h.get_by_label("Browser").click();
        h.run_idle();
        h.get_by_label(&audio).click();
        h.run_idle();
        screenshot(&mut h, &format!("source-gallery-{code}"));
        h.key_press(Key::Escape);
        h.run_idle();
        h.get_by_role_and_label(button, &pick).click();
        h.run_idle();
        assert!(
            h.get_by_role_and_label(button, &apply)
                .accesskit_node()
                .is_disabled()
        );
        assert_eq!(
            h.get_by_label(&audio).accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::False)
        );
        h.get_by_label("Browser").click();
        h.run_idle();
        h.get_by_role_and_label(button, &apply).click();
        h.run_idle();
        h.get_by_label("Browser");
        h.get_by_role_and_label(button, &pick).click();
        h.run_idle();
        h.get_by_label(&ct_i18n::tr("recorder-full-screen")).click();
        h.run_idle();
        let third = format!("{} 3 · 1920 × 1080", ct_i18n::tr("source-display"));
        h.get_by_label(&third).click();
        h.run_idle();
        h.get_by_label(&audio).click();
        h.run_idle();
        screenshot(&mut h, &format!("display-gallery-{code}"));
        h.get_by_role_and_label(button, &apply).click();
        h.run_idle();
        h.get_by_label(&third);
        h.get_by_role_and_label(button, &ct_i18n::tr("recorder-pick-display"))
            .click();
        h.run_idle();
        assert_eq!(
            h.get_by_label(&audio).accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        h.get_by_label(&ct_i18n::tr("dialog-cancel")).click();
        h.run_idle();
        h.get_by_label(&third);
        assert!(app(&mut h).recording.is_none());
        app(&mut h).window_handle = None;
    }
    ct_i18n::set_language(Language::English);
}

pub fn window_picker_flow() {
    use ct_app::settings::{RecordingDefaults, RecordingSource};
    use ct_app::ui::{recorder::RecorderDialog, recorder_webcam::WebcamSetup};
    use ct_capture::win::WindowInfo;
    for (language, code) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = harness(language, ThemeChoice::Dark);
        h.run_idle();
        let defaults = RecordingDefaults {
            source: RecordingSource::Window,
            microphone: false,
            system_audio: false,
            camera: false,
            ..Default::default()
        };
        app(&mut h).window_handle = Some(101);
        app(&mut h).state.recorder_dialog = Some(RecorderDialog::from_devices(
            &defaults,
            Vec::new(),
            vec![
                WindowInfo {
                    handle: 101,
                    title: "Generated editor".into(),
                    process: "fixture.exe".into(),
                },
                WindowInfo {
                    handle: 202,
                    title: "Generated editor".into(),
                    process: "fixture.exe".into(),
                },
            ],
            Vec::new(),
            WebcamSetup::from_devices(&defaults, Vec::new()),
        ));
        h.run_idle();
        let start_label = format!(
            "{}  {}",
            egui_phosphor::regular::RECORD,
            ct_i18n::tr("recorder-start")
        );
        assert!(
            h.get_by_role_and_label(egui::accesskit::Role::Button, &start_label)
                .accesskit_node()
                .is_disabled()
        );
        app(&mut h)
            .state
            .recorder_dialog
            .as_mut()
            .unwrap()
            .set_window_preview(vec![
                preview_frame(101, "Generated editor"),
                preview_frame(202, "Generated editor"),
                preview_frame(303, "Behind"),
            ]);
        open_picker(&mut h);
        screenshot(&mut h, &format!("desktop-window-picker-{code}"));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: egui::pos2(360.0, 320.0),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
        h.run_idle();
        assert!(!app(&mut h).state.recorder_region.is_open());
        h.get_by_label("Generated editor");
        assert!(
            !h.get_by_role_and_label(egui::accesskit::Role::Button, &start_label)
                .accesskit_node()
                .is_disabled()
        );
        let output =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-screens");
        std::fs::create_dir_all(&output).unwrap();
        h.render()
            .unwrap()
            .save(output.join(format!("phase12-window-other-instance-{code}.png")))
            .unwrap();
        open_picker(&mut h);
        h.key_press(Key::Tab);
        h.run_idle();
        h.key_press(Key::Escape);
        h.run_idle();
        h.get_by_label("Generated editor");
        open_picker(&mut h);
        h.key_press(Key::Tab);
        h.run_idle();
        h.key_press(Key::Enter);
        h.run_idle();
        h.get_by_label("Behind");
        // Never start a recorder or invoke a native operation on synthetic handles.
        app(&mut h).window_handle = None;
        app(&mut h).state.recorder_dialog = None;
    }
    ct_i18n::set_language(Language::English);
}

/// Zero is always an invalid HWND: only a read-only validity query can run.
/// The failed Start must keep the real setup modal available for correction/Cancel.
pub fn missing_window_flow() {
    use ct_app::settings::{RecordingDefaults, RecordingSource};
    use ct_app::ui::{recorder::RecorderDialog, recorder_webcam::WebcamSetup};
    use ct_capture::win::WindowInfo;
    for (language, code) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        for (theme, theme_code) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")] {
            let mut h = harness(language, theme);
            h.run_idle();
            let defaults = RecordingDefaults {
                source: RecordingSource::Window,
                microphone: false,
                system_audio: false,
                camera: false,
                ..Default::default()
            };
            app(&mut h).window_handle = None;
            app(&mut h).state.recorder_dialog = Some(RecorderDialog::from_devices(
                &defaults,
                Vec::new(),
                vec![WindowInfo {
                    handle: 0,
                    title: "Generated unavailable window".into(),
                    process: "fixture.exe".into(),
                }],
                Vec::new(),
                WebcamSetup::from_devices(&defaults, Vec::new()),
            ));
            h.run_idle();
            app(&mut h)
                .state
                .recorder_dialog
                .as_mut()
                .unwrap()
                .set_window_preview(vec![preview_frame(0, "Generated unavailable window")]);
            open_picker(&mut h);
            h.key_press(Key::Enter);
            h.run_idle();
            let start = format!(
                "{}  {}",
                egui_phosphor::regular::RECORD,
                ct_i18n::tr("recorder-start")
            );
            let before = app(&mut h).settings.clone();
            h.get_by_role_and_label(egui::accesskit::Role::Button, &start)
                .click();
            h.run_idle();
            assert!(app(&mut h).recording.is_none());
            assert!(app(&mut h).state.recorder_dialog.is_some());
            assert_eq!(app(&mut h).settings, before);
            let message = ct_i18n::tr("recorder-window-missing");
            assert!(
                h.ctx
                    .viewport_rect()
                    .contains_rect(h.get_by_label(&message).rect())
            );
            let output =
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-screens");
            std::fs::create_dir_all(&output).unwrap();
            h.render()
                .unwrap()
                .save(output.join(format!(
                    "phase12-window-unavailable-{code}-{theme_code}.png"
                )))
                .unwrap();
            h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("dialog-cancel"))
                .click();
            h.run_idle();
            assert!(app(&mut h).state.recorder_dialog.is_none());
            assert!(app(&mut h).recording.is_none());
            assert_eq!(app(&mut h).settings, before);
            assert!(!app(&mut h).doc.is_dirty());
        }
    }
    ct_i18n::set_language(Language::English);
}
