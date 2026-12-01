// Release builds are GUI applications without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ct_app::{EditorApp, settings::Settings};
use eframe::egui_wgpu::{self, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew, wgpu};

mod diagnostic_log;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("export") => {
            ct_app::cli::attach_console();
            env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
                .init();
            std::process::exit(ct_app::cli::run_export(&args[1..]));
        }
        Some("--help" | "-h") => {
            ct_app::cli::attach_console();
            println!(
                "{}

{}",
                ct_brand::display_title(),
                ct_app::cli::USAGE
            );
            return Ok(());
        }
        _ => {}
    }
    // A project opens at once, as before. Any other file (an associated
    // `.scenepkg` opened from the shell) is taken like a drop on the window.
    let launch_file = args.first().map(std::path::PathBuf::from);
    let (open_project, launch_file) = match launch_file {
        Some(path) if ct_app::document::is_project_file(&path) => (Some(path), None),
        // Only an existing file; an unknown switch is still ignored.
        other => (None, other.filter(|path| path.is_file())),
    };

    let diagnostic_path = std::env::var_os("CT_DIAGNOSTIC_LOG").map(std::path::PathBuf::from);
    let ordinary =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).build();
    let mut diagnostics = diagnostic_log::install(ordinary, diagnostic_path);
    log::info!("{} starting", ct_brand::display_title());

    let settings_path = Settings::default_path();
    let (settings, unreadable_settings) = settings_path
        .as_deref()
        .map(|path| Settings::load_or_take_over_keeping(path, &Settings::previous_paths()))
        .unwrap_or_default();
    let settings = settings.unwrap_or_default();
    // Text annotations need the system fonts; load them while the window opens.
    ct_draw::preload_fonts();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(ct_brand::APP_NAME)
            .with_app_id(ct_brand::APP_ID)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../assets/icon/cinetake-256.png"
                ))
                .unwrap_or_default(),
            )
            // Reserve an alpha-capable surface for the root region selector. The
            // ordinary editor still clears opaquely and never reads desktop pixels.
            .with_transparent(true)
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: wgpu_options(),
        ..Default::default()
    };
    let result = eframe::run_native(
        ct_brand::APP_ID,
        options,
        Box::new(|cc| {
            let mut app = EditorApp::new(
                &cc.egui_ctx,
                settings,
                settings_path,
                cc.wgpu_render_state.clone(),
            );
            app.check_recovery(&cc.egui_ctx);
            if let Some(kept) = unreadable_settings {
                app.notify(
                    ct_i18n::tr!("settings-unreadable", path = kept.display().to_string()),
                    true,
                );
            }
            if let Some(path) = open_project {
                app.perform(ct_app::app::Pending::Open(Some(path)));
            }
            if let Some(path) = launch_file {
                app.open_launch_files(vec![path]);
            }
            Ok(Box::new(app))
        }),
    );
    diagnostics.finish();
    result
}

/// Uses only the platform's primary graphics API. Initialising Vulkan, DX12 and GL
/// for every GPU in the machine costs well over 100 MB of driver memory and startup
/// time. The `WGPU_BACKEND` environment variable still overrides this.
fn wgpu_options() -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    if wgpu::Backends::from_env().is_none() {
        setup.instance_descriptor.backends = if cfg!(windows) {
            wgpu::Backends::DX12
        } else {
            wgpu::Backends::PRIMARY
        };
    }
    #[cfg(windows)]
    {
        // HWND swapchains ignore alpha. DirectComposition preserves the selector's
        // transparent pixels without changing its window or accessible input surface.
        // Keep the explicit Hwnd override for RenderDoc, which cannot use Visual;
        // that debugging override cannot display the transparent region selector.
        setup
            .instance_descriptor
            .backend_options
            .dx12
            .presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual.with_env();
    }
    // Video work benefits from the discrete GPU (and its hardware encoders).
    setup.power_preference = wgpu::PowerPreference::HighPerformance;
    egui_wgpu::WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn windows_region_selector_requests_alpha_capable_presentation() {
        let WgpuSetup::CreateNew(setup) = wgpu_options().wgpu_setup else {
            panic!("the desktop application must configure its own presentation surface");
        };
        assert_eq!(
            setup
                .instance_descriptor
                .backend_options
                .dx12
                .presentation_system,
            wgpu::Dx12SwapchainKind::from_env().unwrap_or(wgpu::Dx12SwapchainKind::DxgiFromVisual),
            "the default HWND swapchain discards the selector's transparent pixels"
        );
    }
}
