//! The model is set up only from an explicitly downloaded or selected file whose size
//! and SHA-256 match; the saved path survives reloads and other instances' saves.
use super::*;
use crate::settings::Settings;
use std::fs;
use std::time::{Duration, Instant};

fn until(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !condition() {
        assert!(Instant::now() < deadline, "worker did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A small stand-in for the model file.
fn body() -> Vec<u8> {
    (0..48_000u32)
        .map(|i| (i.wrapping_mul(7) % 251) as u8)
        .collect()
}

fn pin_of(body: &[u8], url: String) -> Pin {
    Pin {
        name: FILE_NAME,
        url,
        bytes: body.len() as u64,
        sha: format!("{:x}", Sha256::digest(body)),
    }
}

fn noop() -> Repaint {
    Arc::new(|| {})
}

#[test]
fn the_pin_is_the_released_model_of_its_publisher() {
    assert_eq!(BYTES, 14_975_696);
    assert_eq!(SHA256.len(), 64);
    assert!(
        SHA256
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    assert!(URL.starts_with("https://github.com/PeterL1n/RobustVideoMatting/releases/download/"));
    assert!(URL.ends_with(FILE_NAME));
    assert!(LICENSE_URL.starts_with(PUBLISHER_URL));
    let state = State::default();
    assert_eq!(state.publisher, Publisher::GitHubRelease);
    assert_eq!(state.pin.url, URL);
    #[cfg(windows)]
    {
        let pins = [model_pin()];
        let request = Request {
            directory: DIRECTORY,
            stage_prefix: ".ct-background-model-",
            user_agent: "BackgroundRemovalModelSetup/1",
            publisher: Publisher::GitHubRelease,
            pins: &pins,
            loopback: false,
        };
        assert!(crate::model_fetch::parse_url(URL, &request).is_ok());
        for refused in [
            "http://github.com/PeterL1n/RobustVideoMatting/releases/download/v1.0.0/x.onnx",
            "https://github.com:8443/PeterL1n/RobustVideoMatting/x.onnx",
            "https://huggingface.co/x/y/resolve/main/x.onnx",
            "https://raw.githubusercontent.com/PeterL1n/RobustVideoMatting/master/x.onnx",
            "https://user:secret@github.com/x.onnx",
        ] {
            assert!(
                crate::model_fetch::parse_url(refused, &request).is_err(),
                "{refused}"
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn verbatim_disk_paths_become_plain_and_others_stay() {
    assert_eq!(
        plain(PathBuf::from(r"\\?\C:\Models\x.onnx")),
        PathBuf::from(r"C:\Models\x.onnx")
    );
    for kept in [
        r"C:\Models\x.onnx",
        r"\\?\UNC\server\share\x.onnx",
        "relative/x.onnx",
    ] {
        assert_eq!(plain(PathBuf::from(kept)), PathBuf::from(kept));
    }
}

#[test]
fn only_the_exact_pinned_file_passes() {
    let dir = tempfile::tempdir().unwrap();
    let body = body();
    let pin = pin_of(&body, String::new());
    let good = dir.path().join("good.onnx");
    fs::write(&good, &body).unwrap();
    assert_eq!(verify_pin(&good, &pin), Ok(()));

    assert_eq!(
        verify_pin(&dir.path().join("absent.onnx"), &pin),
        Err(Mismatch::Missing)
    );
    assert_eq!(verify_pin(dir.path(), &pin), Err(Mismatch::Missing));
    let short = dir.path().join("short.onnx");
    fs::write(&short, &body[1..]).unwrap();
    assert_eq!(
        verify_pin(&short, &pin),
        Err(Mismatch::Size(body.len() as u64 - 1))
    );
    let mut changed = body.clone();
    changed[1000] ^= 1;
    let other = dir.path().join("other.onnx");
    fs::write(&other, &changed).unwrap();
    assert_eq!(verify_pin(&other, &pin), Err(Mismatch::Content));
    // Every refusal has a readable reason.
    for mismatch in [
        Mismatch::Missing,
        Mismatch::Size(3),
        Mismatch::Content,
        Mismatch::Unreadable("denied".into()),
    ] {
        assert!(
            !mismatch.message().starts_with("bgr-model-"),
            "{mismatch:?}"
        );
    }
}

#[test]
fn the_setting_is_written_only_when_set_and_merges_like_a_panel() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut settings = Settings::default();
    settings.save_to(&path).unwrap();
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .contains("background_removal_model")
    );

    let model = dir.path().join("models").join(FILE_NAME);
    settings.background_removal_model = Some(model.clone());
    settings.save_to(&path).unwrap();
    assert_eq!(
        Settings::load_from(&path).unwrap().background_removal_model,
        Some(model.clone())
    );

    // Another instance set up a model meanwhile; this one did not touch it.
    let base = Settings::default();
    let disk = Settings {
        background_removal_model: Some(model.clone()),
        ..Settings::default()
    };
    assert_eq!(
        base.merged_onto(&base, &disk).background_removal_model,
        Some(model.clone())
    );
    // This instance's own change wins, also a removal.
    let mut ours = disk.clone();
    ours.background_removal_model = None;
    assert_eq!(
        ours.merged_onto(&disk, &disk).background_removal_model,
        None
    );
}

fn app(ctx: &egui::Context, settings_path: PathBuf) -> EditorApp {
    let settings = Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    settings.save_to(&settings_path).unwrap();
    EditorApp::new_without_playback(ctx, settings, Some(settings_path), None)
}

#[test]
fn selected_files_are_checked_before_they_are_saved() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let settings_path = dir.path().join("settings.json");
    let ctx = egui::Context::default();
    let mut app = app(&ctx, settings_path.clone());
    let body = body();
    app.state.background_model.pin = pin_of(&body, String::new());
    app.state.background_model.open = true;

    let wrong = dir.path().join("wrong.onnx");
    fs::write(&wrong, &body[..100]).unwrap();
    app.state.background_model.check(wrong, true, noop());
    until(|| {
        update(&mut app, &ctx);
        !app.state.background_model.checking()
    });
    assert!(matches!(
        app.state.background_model.status,
        Status::Failed(_)
    ));
    assert_eq!(app.settings.background_removal_model, None);

    let good = dir.path().join("good.onnx");
    fs::write(&good, &body).unwrap();
    app.state.background_model.check(good.clone(), true, noop());
    until(|| {
        update(&mut app, &ctx);
        !app.state.background_model.checking()
    });
    assert_eq!(
        app.state.background_model.status,
        Status::Selected(good.clone())
    );
    assert_eq!(app.settings.background_removal_model, Some(good.clone()));
    assert_eq!(
        Settings::load_from(&settings_path)
            .unwrap()
            .background_removal_model,
        Some(good.clone()),
        "saved for later sessions"
    );

    // Opening the setup checks the saved file again and finds a changed one.
    let mut changed = body.clone();
    changed[0] ^= 0xff;
    fs::write(&good, &changed).unwrap();
    app.state.background_model.open = false;
    open(&mut app, &ctx);
    until(|| {
        update(&mut app, &ctx);
        !app.state.background_model.checking()
    });
    assert_eq!(
        app.state.background_model.saved,
        Saved::Invalid(Mismatch::Content)
    );

    // Forgetting the model keeps the file.
    select(&mut app, None);
    assert_eq!(app.settings.background_removal_model, None);
    assert!(good.is_file());
    assert_eq!(
        Settings::load_from(&settings_path)
            .unwrap()
            .background_removal_model,
        None
    );
}

/// A one-request loopback HTTP server for `body`.
#[cfg(windows)]
fn serve(body: Vec<u8>) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let Ok((mut stream, peer)) = listener.accept() else {
            return;
        };
        assert!(peer.ip().is_loopback());
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut header = Vec::new();
        while !header.ends_with(b"\r\n\r\n") && header.len() < 8192 {
            let mut byte = [0];
            if stream.read_exact(&mut byte).is_err() {
                return;
            }
            header.push(byte[0]);
        }
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
    });
    format!("http://{address}/{FILE_NAME}")
}

#[cfg(windows)]
#[test]
fn downloads_publish_a_new_folder_and_set_up_the_model() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("models");
    fs::create_dir(&parent).unwrap();
    let ctx = egui::Context::default();
    let mut app = app(&ctx, dir.path().join("settings.json"));
    let body = body();
    let state = &mut app.state.background_model;
    state.pin = pin_of(&body, serve(body.clone()));
    state.loopback = true;
    state.open = true;
    state.parent = Some(parent.clone());
    assert!(state.start(noop()));
    until(|| {
        update(&mut app, &ctx);
        !app.state.background_model.busy()
    });
    // The plain form of the canonical folder the download published (no `\\?\`).
    let model = plain(
        parent
            .canonicalize()
            .unwrap()
            .join(DIRECTORY)
            .join(FILE_NAME),
    );
    assert!(!model.to_string_lossy().starts_with(r"\\?\"), "{model:?}");
    assert_eq!(
        app.state.background_model.status,
        Status::Selected(model.clone())
    );
    assert_eq!(fs::read(&model).unwrap(), body);
    assert_eq!(app.settings.background_removal_model, Some(model.clone()));
    // Only the new folder: no staging folder is left behind.
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);

    // A second download into the same parent never replaces the folder.
    let state = &mut app.state.background_model;
    state.pin.url = serve(body.clone());
    assert!(state.start(noop()));
    until(|| {
        update(&mut app, &ctx);
        !app.state.background_model.busy()
    });
    assert_eq!(
        app.state.background_model.status,
        Status::Failed("cap-model-download-collision".into())
    );
    assert_eq!(fs::read(&model).unwrap(), body);
}

#[cfg(windows)]
#[test]
fn wrong_downloads_are_refused_and_closing_never_sets_up_a_model() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = app(&ctx, dir.path().join("settings.json"));
    let body = body();

    // Other content than pinned: nothing is published or set up.
    let refused = dir.path().join("refused");
    fs::create_dir(&refused).unwrap();
    let mut changed = body.clone();
    changed[7] ^= 1;
    let state = &mut app.state.background_model;
    state.pin = pin_of(&body, serve(changed));
    state.loopback = true;
    state.open = true;
    state.parent = Some(refused.clone());
    assert!(state.start(noop()));
    until(|| {
        update(&mut app, &ctx);
        !app.state.background_model.busy()
    });
    assert_eq!(
        app.state.background_model.status,
        Status::Failed("cap-model-download-integrity-error".into())
    );
    assert_eq!(fs::read_dir(&refused).unwrap().count(), 0);
    assert_eq!(app.settings.background_removal_model, None);

    // Closed while downloading: cancelled, or saved but not set up.
    let closed = dir.path().join("closed");
    fs::create_dir(&closed).unwrap();
    let state = &mut app.state.background_model;
    state.pin = pin_of(&body, serve(body.clone()));
    state.parent = Some(closed);
    state.status = Status::Idle;
    assert!(state.start(noop()));
    state.open = false;
    until(|| {
        update(&mut app, &ctx);
        !app.state.background_model.busy()
    });
    assert!(
        matches!(
            app.state.background_model.status,
            Status::Cancelled | Status::Saved(_)
        ),
        "{:?}",
        app.state.background_model.status
    );
    assert_eq!(app.settings.background_removal_model, None);
}

#[test]
fn the_window_offers_its_actions_by_name_and_selects_a_checked_file() {
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let settings_path = dir.path().join("settings.json");
    let body = body();
    let good = dir.path().join("good.onnx");
    fs::write(&good, &body).unwrap();
    let pin = pin_of(&body, String::new());
    let chosen = good.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = app(ui.ctx(), settings_path.clone());
                    let model = &mut app.state.background_model;
                    model.pin = pin.clone();
                    let chosen = chosen.clone();
                    model.file_picker = Some(Box::new(move || Some(chosen.clone())));
                    app
                });
                if !app.state.background_model.open {
                    app.execute(ui.ctx(), crate::actions::Action::BackgroundRemovalModel);
                }
                update(app, ui.ctx());
                show_window(app, ui.ctx());
            },
            None,
        );
    h.run_steps(3);
    for key in [
        "bgr-model-select-existing",
        "bgr-model-choose-folder",
        "bgr-model-start",
        "bgr-model-cancel",
    ] {
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key));
    }
    h.get_by_label(&ct_i18n::tr("bgr-model-none"));
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("bgr-model-select-existing"))
        .click();
    until(|| {
        h.run_steps(1);
        h.state()
            .as_ref()
            .unwrap()
            .settings
            .background_removal_model
            .is_some()
    });
    h.run_steps(3);
    let app = h.state().as_ref().unwrap();
    assert_eq!(app.settings.background_removal_model, Some(good.clone()));
    h.get_by_label(&ct_i18n::tr!(
        "bgr-model-ready",
        path = good.display().to_string()
    ));
}
