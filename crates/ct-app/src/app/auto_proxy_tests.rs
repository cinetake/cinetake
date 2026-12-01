//! The opt-in preference connects ordinary import adoption to automatic proxies.
use super::*;
use crate::proxies::{Profile, Status};
use crate::ui::media_bin::commands::Command;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(30);

/// A lossless generated video; 2048 x 1152 stores more pixels than Full HD.
fn video(path: &Path, width: u32, height: u32) {
    let mut writer = ct_media::MediaWriter::create(
        path,
        Some(&ct_media::VideoSettings {
            encoder: "ffv1".into(),
            width,
            height,
            frame_rate: FrameRate::new(25, 1),
            rate: ct_media::RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        }),
        None,
        &[],
    )
    .unwrap();
    for value in [40u8, 120] {
        writer
            .write_video(
                &[value, 80, 160, 255].repeat((width * height) as usize),
                width,
                height,
            )
            .unwrap();
    }
    writer.finish().unwrap();
}

fn audio(path: &Path) {
    let mut writer = ct_media::MediaWriter::create(
        path,
        None,
        Some(&ct_media::AudioSettings {
            encoder: "pcm_s16le".into(),
            sample_rate: 48_000,
            channels: 1,
            bitrate: None,
        }),
        &[],
    )
    .unwrap();
    writer.write_audio(&[0.25; 4800]).unwrap();
    writer.finish().unwrap();
}

/// A 4 x 2 24-bit BMP still.
fn still(path: &Path) {
    let mut bytes = vec![0u8; 78];
    bytes[..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&78u32.to_le_bytes());
    bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&4i32.to_le_bytes());
    bytes[22..26].copy_from_slice(&2i32.to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
    bytes[34..38].copy_from_slice(&24u32.to_le_bytes());
    std::fs::write(path, &bytes).unwrap();
}

fn editor(ctx: &Context, cache: &Path, enabled: bool) -> EditorApp {
    let mut settings = tests::settings();
    settings.paths.recordings = Some(cache.join("recordings"));
    settings.paths.media_cache = Some(cache.to_owned());
    settings.performance.auto_preview_proxies = enabled;
    let app = EditorApp::new_without_playback(ctx, settings, None, None);
    assert!(
        app.media.proxy_cache().proxy_epoch().is_some(),
        "disk cache"
    );
    app
}

/// Counts actual proxy workers; `held` keeps that ordinal waiting.
struct Gate {
    count: Arc<AtomicUsize>,
    entered: crossbeam_channel::Receiver<usize>,
    release: crossbeam_channel::Sender<()>,
}

fn gate(app: &mut EditorApp, held: Option<usize>) -> Gate {
    let count = Arc::new(AtomicUsize::new(0));
    let counted = count.clone();
    let (entered, observed) = crossbeam_channel::unbounded();
    let (release, resume) = crossbeam_channel::bounded(1);
    app.proxies.set_before_work(Some(Arc::new(move || {
        let ordinal = counted.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = entered.send(ordinal);
        if Some(ordinal) == held {
            resume
                .recv_timeout(WAIT)
                .expect("release the held automatic proxy worker");
        }
    })));
    Gate {
        count,
        entered: observed,
        release,
    }
}

/// Waits for the probes, then runs the frame's adoption step.
fn adopt(app: &mut EditorApp, ctx: &Context, count: usize) {
    let until = Instant::now() + WAIT;
    while app.media.is_busy() || app.media.is_settling() || app.media.entries().len() < count {
        app.media.poll(ctx);
        assert!(Instant::now() < until, "generated imports did not settle");
        std::thread::sleep(Duration::from_millis(2));
    }
    app.adopt_imported_media();
}

fn drive(app: &mut EditorApp, ctx: &Context) {
    let until = Instant::now() + WAIT;
    loop {
        app.media.poll(ctx);
        app.sync_preview_proxies(ctx);
        if !app.proxies.busy() && app.proxies.automatic_waiting() == 0 {
            break;
        }
        assert!(
            Instant::now() < until,
            "automatic proxy work did not settle"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn media_id(app: &EditorApp, path: &Path) -> MediaId {
    app.root_project()
        .media
        .iter()
        .find(|item| item.path == path)
        .map(|item| item.id)
        .expect("imported into the project")
}

#[test]
fn automatic_preview_proxies_are_opt_in_and_only_for_heavy_videos() {
    let directory = tempfile::tempdir().unwrap();
    let heavy = directory.path().join("heavy.mkv");
    video(&heavy, 2048, 1152);
    let ctx = Context::default();

    // Off (the default): a heavy import starts no proxy job.
    let mut off = editor(&ctx, &directory.path().join("cache-off"), false);
    assert!(!Settings::default().performance.auto_preview_proxies);
    let off_gate = gate(&mut off, None);
    off.import_files(vec![heavy.clone()]);
    adopt(&mut off, &ctx, 1);
    let id = media_id(&off, &heavy);
    assert!(crate::proxies::is_heavy_video(
        &off.root_project().media(id).unwrap().info
    ));
    assert_eq!(off.proxies.automatic_waiting(), 0);
    drive(&mut off, &ctx);
    assert_eq!(off_gate.count.load(Ordering::SeqCst), 0);
    assert_eq!(off.proxies.status(id), Status::Idle);
    // Enabling it later does not convert media imported before.
    off.settings.performance.auto_preview_proxies = true;
    drive(&mut off, &ctx);
    assert_eq!(off_gate.count.load(Ordering::SeqCst), 0);
    drop(off);

    // On: of a heavy video, a light video, audio and a still, only the heavy
    // video gets exactly one default-profile job once probed and adopted.
    let paths = ["heavy-on.mkv", "light.mkv", "tone.wav", "still.bmp"]
        .map(|name| directory.path().join(name));
    std::fs::copy(&heavy, &paths[0]).unwrap();
    video(&paths[1], 64, 48);
    audio(&paths[2]);
    still(&paths[3]);
    let mut on = editor(&ctx, &directory.path().join("cache-on"), true);
    let on_gate = gate(&mut on, None);
    on.import_files(paths.to_vec());
    adopt(&mut on, &ctx, paths.len());
    let ids = paths.each_ref().map(|path| media_id(&on, path));
    assert_eq!(on.proxies.automatic_waiting(), 1);
    let kinds = ids.map(|id| on.root_project().media(id).unwrap().info.kind());
    assert_eq!(
        kinds,
        [
            Some(ct_model::MediaKind::Video),
            Some(ct_model::MediaKind::Video),
            Some(ct_model::MediaKind::Audio),
            Some(ct_model::MediaKind::Image),
        ]
    );
    let (undo, revision) = (on.doc.editor.undo_id(), on.doc.editor.revision());
    on.sync_preview_proxies(&ctx);
    assert!(on.proxies.busy(), "dispatched in the same frame");
    drive(&mut on, &ctx);
    assert_eq!(on_gate.count.load(Ordering::SeqCst), 1);
    assert!(
        matches!(on.proxies.status(ids[0]), Status::Ready { streams: 1, .. }),
        "{:?}",
        on.proxies.status(ids[0])
    );
    assert_eq!(on.proxies.profile(ids[0]), Some(Profile::default()));
    assert!(on.proxies.enabled(ids[0]));
    for id in &ids[1..] {
        assert_eq!(on.proxies.status(*id), Status::Idle);
        assert_eq!(on.proxies.ready_streams(*id), 0);
    }
    // Runtime-only: no undo step, edit or project change.
    assert_eq!(on.doc.editor.undo_id(), undo);
    assert_eq!(on.doc.editor.revision(), revision);
    drop(on);
}

#[test]
fn removing_imported_heavy_videos_cancels_their_automatic_proxies() {
    let directory = tempfile::tempdir().unwrap();
    let paths = ["first.mkv", "second.mkv"].map(|name| directory.path().join(name));
    video(&paths[0], 2048, 1152);
    std::fs::copy(&paths[0], &paths[1]).unwrap();
    let ctx = Context::default();
    let mut app = editor(&ctx, &directory.path().join("cache"), true);
    let gate = gate(&mut app, Some(1));
    app.import_files(paths.to_vec());
    adopt(&mut app, &ctx, 2);
    let ids = paths.each_ref().map(|path| media_id(&app, path));
    app.sync_preview_proxies(&ctx);
    let held = gate.entered.recv_timeout(WAIT) == Ok(1);
    let running = ids
        .iter()
        .position(|id| matches!(app.proxies.status(*id), Status::Running { .. }));
    let waiting = app.proxies.automatic_waiting();
    let (running_id, waiting_id) = match running {
        Some(0) | None => (ids[0], ids[1]),
        Some(_) => (ids[1], ids[0]),
    };
    // The user removes the waiting video, then the one being converted.
    app.remove_media(waiting_id);
    app.sync_preview_proxies(&ctx);
    let discarded = app.proxies.automatic_waiting() == 0;
    app.remove_media(running_id);
    app.sync_preview_proxies(&ctx);
    let cancelling = app.proxies.status(running_id) == Status::Cancelling;
    // Release and join precede assertions, even when an owner control regresses.
    gate.release.send(()).unwrap();
    drive(&mut app, &ctx);
    assert!(held && running.is_some() && discarded && cancelling);
    assert_eq!(waiting, 1);
    assert_eq!(gate.count.load(Ordering::SeqCst), 1);
    assert!(app.root_project().media.is_empty());
    // Undo restores the items, not the cancelled automatic work.
    app.execute(&ctx, Action::Undo);
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.root_project().media.len(), 2);
    drive(&mut app, &ctx);
    assert_eq!(gate.count.load(Ordering::SeqCst), 1);
    for id in ids {
        assert_eq!(app.proxies.ready_streams(id), 0);
        assert!(!matches!(app.proxies.status(id), Status::Ready { .. }));
    }
    drop(app);
}

#[test]
fn recordings_and_replaced_documents_get_no_automatic_proxy() {
    let directory = tempfile::tempdir().unwrap();
    let recording = directory.path().join("recording.mkv");
    let imported = directory.path().join("imported.mkv");
    video(&recording, 2048, 1152);
    std::fs::copy(&recording, &imported).unwrap();
    let ctx = Context::default();
    let mut app = editor(&ctx, &directory.path().join("cache"), true);
    let gate = gate(&mut app, None);
    // A recording placed by the recorder stays with the explicit commands.
    app.import_recording(
        recording.clone(),
        directory.path().join("absent-cursor.json"),
    );
    adopt(&mut app, &ctx, 1);
    let id = media_id(&app, &recording);
    assert!(crate::proxies::is_heavy_video(
        &app.root_project().media(id).unwrap().info
    ));
    assert_eq!(app.proxies.automatic_waiting(), 0);
    drive(&mut app, &ctx);
    assert_eq!(gate.count.load(Ordering::SeqCst), 0);
    // A waiting candidate expires with its document.
    app.import_files(vec![imported.clone()]);
    adopt(&mut app, &ctx, 2);
    assert_eq!(app.proxies.automatic_waiting(), 1);
    app.load_document(crate::document::Document::new(Project::default(), None));
    assert_eq!(app.proxies.automatic_waiting(), 0);
    drive(&mut app, &ctx);
    assert_eq!(gate.count.load(Ordering::SeqCst), 0);
    drop(app);
}

/// Two copies of one heavy video; the first automatic job is running and held.
fn two_heavy_running(
    directory: &Path,
    ctx: &Context,
    extra: Option<&Path>,
) -> (EditorApp, Gate, [MediaId; 2]) {
    let paths = ["first.mkv", "second.mkv"].map(|name| directory.join(name));
    video(&paths[0], 2048, 1152);
    std::fs::copy(&paths[0], &paths[1]).unwrap();
    let mut app = editor(ctx, &directory.join("cache"), true);
    let gate = gate(&mut app, Some(1));
    let mut imports = paths.to_vec();
    imports.extend(extra.map(Path::to_owned));
    app.import_files(imports.clone());
    adopt(&mut app, ctx, imports.len());
    let ids = paths.each_ref().map(|path| media_id(&app, path));
    app.sync_preview_proxies(ctx);
    (app, gate, ids)
}

fn running(app: &EditorApp, ids: &[MediaId]) -> Option<MediaId> {
    ids.iter()
        .copied()
        .find(|id| matches!(app.proxies.status(*id), Status::Running { .. }))
}

#[test]
fn explicit_proxy_commands_take_priority_over_automatic_work() {
    let directory = tempfile::tempdir().unwrap();
    let light = directory.path().join("light.mkv");
    video(&light, 64, 48);
    let ctx = Context::default();
    let (mut app, gate, heavy) = two_heavy_running(directory.path(), &ctx, Some(&light));
    let light = media_id(&app, &light);
    let held = gate.entered.recv_timeout(WAIT) == Ok(1);
    let automatic = running(&app, &heavy);
    // A running automatic job leaves every explicit proxy command available.
    let available = Command::GenerateProxy360.enabled_for(&app, light)
        && heavy
            .iter()
            .all(|id| Command::GenerateProxy1080.enabled_for(&app, *id))
        && Command::GenerateProxyBatch.enabled(&app);
    Command::GenerateProxy360.execute_for(&mut app, &ctx, light);
    // Accepted at once; explicit work now refuses further explicit admission.
    let accepted = matches!(app.proxies.status(light), Status::Running { .. })
        && running(&app, &heavy).is_none()
        && !Command::GenerateProxy.enabled_for(&app, heavy[0])
        && !Command::GenerateProxyBatch.enabled(&app);
    gate.release.send(()).unwrap();
    drive(&mut app, &ctx);
    assert!(held && automatic.is_some() && available && accepted);
    assert_eq!(
        gate.count.load(Ordering::SeqCst),
        4,
        "preempted, explicit, then both automatic jobs"
    );
    assert_eq!(app.proxies.profile(light), Some(Profile::P360));
    for id in heavy {
        assert!(
            matches!(app.proxies.status(id), Status::Ready { streams: 1, .. }),
            "{:?}",
            app.proxies.status(id)
        );
        assert_eq!(app.proxies.profile(id), Some(Profile::default()));
    }
    drop(app);
}

#[test]
fn the_proxy_batch_picker_holds_automatic_work_until_it_closes() {
    let directory = tempfile::tempdir().unwrap();
    let heavy = directory.path().join("heavy.mkv");
    video(&heavy, 2048, 1152);
    let ctx = Context::default();
    let mut app = editor(&ctx, &directory.path().join("cache"), true);
    let gate = gate(&mut app, None);
    app.import_files(vec![heavy.clone()]);
    adopt(&mut app, &ctx, 1);
    let id = media_id(&app, &heavy);
    crate::ui::proxy_batch::open(&mut app);
    assert!(app.state.proxy_batch.is_open());
    for _ in 0..3 {
        app.media.poll(&ctx);
        app.sync_preview_proxies(&ctx);
    }
    assert!(!app.proxies.busy());
    assert_eq!(app.proxies.automatic_waiting(), 1);
    assert_eq!(gate.count.load(Ordering::SeqCst), 0);
    app.state.proxy_batch = Default::default();
    drive(&mut app, &ctx);
    assert_eq!(gate.count.load(Ordering::SeqCst), 1);
    assert!(matches!(app.proxies.status(id), Status::Ready { .. }));
    drop(app);
}

#[cfg(windows)]
#[test]
fn capture_preempts_and_holds_automatic_work() {
    let directory = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let (mut app, gate, heavy) = two_heavy_running(directory.path(), &ctx, None);
    let held = gate.entered.recv_timeout(WAIT) == Ok(1);
    let automatic = running(&app, &heavy);
    // The recorder's region picker opens: capture now owns the machine.
    let mut output = ctx.run_ui(Default::default(), |ui| {
        app.state
            .recorder_region
            .open(
                ui.ctx(),
                ct_capture::region::Monitor {
                    id: "display".into(),
                    origin: [0, 0],
                    size: [1920, 1080],
                },
                [0, 0, 640, 360],
                None,
            )
            .unwrap();
    });
    // No renderer: the frame's texture uploads are dropped on purpose.
    output.textures_delta.clear();
    let capture = app.is_recorder_open();
    app.sync_preview_proxies(&ctx);
    let preempted = running(&app, &heavy).is_none() && !app.proxies.explicit_busy();
    gate.release.send(()).unwrap();
    // The preempted worker retires and nothing new starts during capture.
    let until = Instant::now() + WAIT;
    while app.proxies.busy() {
        app.media.poll(&ctx);
        app.sync_preview_proxies(&ctx);
        assert!(Instant::now() < until, "preempted worker did not retire");
        std::thread::sleep(Duration::from_millis(2));
    }
    for _ in 0..3 {
        app.sync_preview_proxies(&ctx);
    }
    let waiting = app.proxies.automatic_waiting();
    let launched = gate.count.load(Ordering::SeqCst);
    let no_outcome = heavy
        .iter()
        .all(|id| app.proxies.status(*id) == Status::Idle);
    // Capture ended: both candidates continue.
    app.state.recorder_region = Default::default();
    drive(&mut app, &ctx);
    assert!(held && automatic.is_some() && capture && preempted && no_outcome);
    assert_eq!((waiting, launched), (2, 1));
    assert_eq!(gate.count.load(Ordering::SeqCst), 3);
    for id in heavy {
        assert!(matches!(app.proxies.status(id), Status::Ready { .. }));
    }
    drop(app);
}
