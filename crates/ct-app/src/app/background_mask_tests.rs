//! Background removal analysis of imported clips: masks are computed once per span
//! and model, cached, bound for preview and export, and dropped when stale; a missing
//! or changed model, a reconfigured cache and Cancel leave no mask behind.
use super::*;
use crate::mask_analysis::{self, Factory, Failure, Segmenter};
use crate::media_cache::proxy::Failure as CacheFailure;
use crate::model_fetch::Pin;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(60);
const FRAMES: u8 = 20;

/// Frame `i` is a uniform grey of `20 + 8 i`, at 25 fps.
fn video(path: &Path) {
    let mut writer = ct_media::MediaWriter::create(
        path,
        Some(&ct_media::VideoSettings {
            encoder: "ffv1".into(),
            width: 64,
            height: 32,
            frame_rate: FrameRate::new(25, 1),
            rate: ct_media::RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        }),
        None,
        &[],
    )
    .unwrap();
    for i in 0..FRAMES {
        let v = 20 + i * 8;
        writer
            .write_video(&[v, v, v, 255].repeat(64 * 32), 64, 32)
            .unwrap();
    }
    writer.finish().unwrap();
}

/// A stand-in segmenter: the inverted red channel. Counts its pictures; with a gate
/// it waits for a release at its first picture.
struct Invert {
    calls: Arc<AtomicUsize>,
    gate: Option<(
        crossbeam_channel::Sender<()>,
        crossbeam_channel::Receiver<()>,
    )>,
}

impl Segmenter for Invert {
    fn alpha(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0
            && let Some((entered, release)) = &self.gate
        {
            let _ = entered.send(());
            let _ = release.recv_timeout(WAIT);
        }
        assert_eq!(rgba.len(), (width * height * 4) as usize);
        Ok(rgba.as_chunks::<4>().0.iter().map(|p| 255 - p[0]).collect())
    }
}

struct Backend {
    calls: Arc<AtomicUsize>,
    factory: Factory,
}

fn backend(
    gate: Option<(
        crossbeam_channel::Sender<()>,
        crossbeam_channel::Receiver<()>,
    )>,
) -> Backend {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let gate = std::sync::Mutex::new(gate);
    let factory: Factory = Arc::new(move |model: Vec<u8>| {
        assert_eq!(model, MODEL, "the checked model bytes are used");
        Box::new(Invert {
            calls: Arc::clone(&counted),
            gate: gate.lock().unwrap().take(),
        }) as Box<dyn Segmenter>
    });
    Backend { calls, factory }
}

const MODEL: &[u8] = b"a stand-in for the pinned model file";

fn pin() -> Pin {
    Pin {
        name: crate::background_model::FILE_NAME,
        url: String::new(),
        bytes: MODEL.len() as u64,
        sha: format!("{:x}", Sha256::digest(MODEL)),
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    ctx: Context,
    app: EditorApp,
    source: PathBuf,
    clip: ClipId,
}

fn fixture(backend: &Backend, model: Option<&[u8]>) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("camera.mkv");
    video(&source);
    let mut settings = tests::settings();
    settings.paths.recordings = Some(dir.path().join("recordings"));
    settings.paths.media_cache = Some(dir.path().join("cache"));
    if let Some(bytes) = model {
        let path = dir.path().join("model.onnx");
        std::fs::write(&path, bytes).unwrap();
        settings.background_removal_model = Some(path);
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, settings, None, None);
    assert!(
        app.media.proxy_cache().proxy_epoch().is_some(),
        "disk cache"
    );
    app.mask_analysis
        .use_backend(Arc::clone(&backend.factory), pin());
    app.import_files(vec![source.clone()]);
    let until = Instant::now() + WAIT;
    while app.media.is_busy() || app.media.is_settling() || app.media.entries().is_empty() {
        app.media.poll(&ctx);
        assert!(Instant::now() < until, "import did not settle");
        std::thread::sleep(Duration::from_millis(2));
    }
    app.adopt_imported_media();
    let media = app.root_project().media[0].id;
    let clip = app
        .add_media_to_timeline(media, 0, Time::ZERO)
        .expect("clip added");
    Fixture {
        dir,
        ctx,
        app,
        source,
        clip,
    }
}

fn drive(app: &mut EditorApp, ctx: &Context) {
    let until = Instant::now() + WAIT;
    loop {
        mask_analysis::update(app, ctx);
        if !app.mask_analysis.busy() {
            return;
        }
        assert!(Instant::now() < until, "analysis did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn clips_get_a_cached_mask_of_the_span_they_show() {
    let backend = backend(None);
    let mut f = fixture(&backend, Some(MODEL));
    let (undo, revision) = (f.app.doc.editor.undo_id(), f.app.doc.editor.revision());
    let request = mask_analysis::request_for(&f.app, f.clip).expect("moving picture");
    let span = request.span.clone();
    assert_eq!(span.start, Time::ZERO);
    assert!(f.app.mask_analysis.enqueue(request.clone()));
    assert!(
        !f.app.mask_analysis.enqueue(request.clone()),
        "already waiting"
    );
    drive(&mut f.app, &f.ctx);
    assert_eq!(f.app.mask_analysis.failure(), None);
    assert_eq!(backend.calls.load(Ordering::SeqCst), usize::from(FRAMES));
    let masks = f.app.mask_analysis.masks();
    let stream = request.stream;
    for t in [span.start, Time::from_millis(390), span.end - Time(1)] {
        assert!(masks.binding(&f.source, stream, t).is_some(), "{t:?}");
    }
    assert!(masks.binding(&f.source, stream, span.end).is_none());
    assert!(
        !f.app.mask_analysis.enqueue(request.clone()),
        "already finished"
    );
    // Analysis leaves the project, its history and the settings alone.
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    assert_eq!(f.app.doc.editor.revision(), revision);

    // Another editor with the same cache finds the mask without analysing again.
    let again = backend_counted_cache_hit(&f);
    assert_eq!(again, 0);
}

/// Runs the same request in a second editor sharing the first one's cache folder
/// and returns how many pictures its segmenter saw.
fn backend_counted_cache_hit(f: &Fixture) -> usize {
    let backend = backend(None);
    let mut settings = f.app.settings.clone();
    settings.paths.media_cache = Some(f.dir.path().join("cache"));
    let mut app = EditorApp::new_without_playback(&f.ctx, settings, None, None);
    app.mask_analysis
        .use_backend(Arc::clone(&backend.factory), pin());
    app.import_files(vec![f.source.clone()]);
    let until = Instant::now() + WAIT;
    while app.media.is_busy() || app.media.is_settling() || app.media.entries().is_empty() {
        app.media.poll(&f.ctx);
        assert!(Instant::now() < until, "import did not settle");
        std::thread::sleep(Duration::from_millis(2));
    }
    app.adopt_imported_media();
    let media = app.root_project().media[0].id;
    let clip = app.add_media_to_timeline(media, 0, Time::ZERO).unwrap();
    let request = mask_analysis::request_for(&app, clip).unwrap();
    assert!(app.mask_analysis.enqueue(request.clone()));
    drive(&mut app, &f.ctx);
    assert_eq!(app.mask_analysis.failure(), None);
    assert!(
        app.mask_analysis
            .masks()
            .binding(&f.source, request.stream, request.span.start)
            .is_some()
    );
    backend.calls.load(Ordering::SeqCst)
}

#[test]
fn a_missing_or_changed_model_refuses_before_any_picture() {
    for (model, expected) in [
        (None, Failure::NoModel),
        (
            Some(&b"a stand-in for the pinned model filE"[..]),
            Failure::Model(crate::background_model::Mismatch::Content),
        ),
    ] {
        let backend = backend(None);
        let mut f = fixture(&backend, model);
        let request = mask_analysis::request_for(&f.app, f.clip).unwrap();
        assert!(f.app.mask_analysis.enqueue(request));
        drive(&mut f.app, &f.ctx);
        assert_eq!(f.app.mask_analysis.failure(), Some(&expected));
        assert_eq!(backend.calls.load(Ordering::SeqCst), 0);
        assert!(f.app.mask_analysis.masks().is_empty());
    }
}

#[test]
fn results_for_a_reconfigured_cache_are_not_used() {
    let backend = backend(None);
    let mut f = fixture(&backend, Some(MODEL));
    let request = mask_analysis::request_for(&f.app, f.clip).unwrap();
    assert!(f.app.mask_analysis.enqueue(request));
    mask_analysis::update(&mut f.app, &f.ctx);
    let until = Instant::now() + WAIT;
    while !f.app.mask_analysis.job_finished() {
        assert!(Instant::now() < until, "worker did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
    // The cache moves to another folder before the result is collected.
    f.app
        .media
        .configure_cache(Some(crate::media_cache::CacheConfig {
            directory: f.dir.path().join("other-cache"),
            max_bytes: 256 << 20,
        }));
    drive(&mut f.app, &f.ctx);
    assert_eq!(f.app.mask_analysis.failure(), Some(&Failure::Stale));
    assert!(f.app.mask_analysis.masks().is_empty());
}

#[test]
fn cancel_stops_the_running_analysis_without_a_mask() {
    let (entered_tx, entered) = crossbeam_channel::bounded(1);
    let (release, release_rx) = crossbeam_channel::bounded(1);
    let backend = backend(Some((entered_tx, release_rx)));
    let mut f = fixture(&backend, Some(MODEL));
    let request = mask_analysis::request_for(&f.app, f.clip).unwrap();
    assert!(f.app.mask_analysis.enqueue(request));
    mask_analysis::update(&mut f.app, &f.ctx);
    entered.recv_timeout(WAIT).expect("analysis started");
    assert!(f.app.mask_analysis.progress().is_some());
    f.app.mask_analysis.cancel_all();
    release.send(()).unwrap();
    drive(&mut f.app, &f.ctx);
    assert_eq!(
        f.app.mask_analysis.failure(),
        Some(&Failure::Cache(CacheFailure::Cancelled))
    );
    assert!(f.app.mask_analysis.masks().is_empty());
    assert!(backend.calls.load(Ordering::SeqCst) < usize::from(FRAMES));
}

/// The whole chain with the real pinned model (set `CT_RVM_MODEL` to its file):
/// model check, tract inference on decoded pictures, cache publication and binding.
#[test]
#[ignore = "needs CT_RVM_MODEL"]
fn the_pinned_model_analyses_an_imported_clip() {
    let model = PathBuf::from(std::env::var_os("CT_RVM_MODEL").expect("CT_RVM_MODEL"));
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("camera.mkv");
    video(&source);
    let mut settings = tests::settings();
    settings.paths.recordings = Some(dir.path().join("recordings"));
    settings.paths.media_cache = Some(dir.path().join("cache"));
    settings.background_removal_model = Some(model);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, settings, None, None);
    app.import_files(vec![source.clone()]);
    let until = Instant::now() + WAIT;
    while app.media.is_busy() || app.media.is_settling() || app.media.entries().is_empty() {
        app.media.poll(&ctx);
        assert!(Instant::now() < until, "import did not settle");
        std::thread::sleep(Duration::from_millis(2));
    }
    app.adopt_imported_media();
    let media = app.root_project().media[0].id;
    let clip = app.add_media_to_timeline(media, 0, Time::ZERO).unwrap();
    let request = mask_analysis::request_for(&app, clip).unwrap();
    assert!(app.mask_analysis.enqueue(request.clone()));
    drive(&mut app, &ctx);
    assert_eq!(app.mask_analysis.failure(), None);
    assert!(
        app.mask_analysis
            .masks()
            .binding(&source, request.stream, request.span.start)
            .is_some()
    );
}

// ---------------------------------------------------------------- the effect (phase 4)

use crate::mask_analysis::ClipMask;
use crate::ui::visual_fx::{FxKind, FxPayload, commands::Command as FxCommand};
use ct_engine::background_masks::BackgroundMasks;

fn enable(f: &mut Fixture) {
    crate::ui::visual_fx::apply(
        &mut f.app,
        &[f.clip],
        FxPayload::Effect(FxKind::BackgroundRemoval),
    );
    assert!(
        f.app
            .root_project()
            .timeline
            .clip(f.clip)
            .unwrap()
            .effects
            .background_removal
            .is_some()
    );
}

/// Runs analysis until nothing is running or waiting.
fn settle(f: &mut Fixture) {
    drive(&mut f.app, &f.ctx);
    // `update` queues the effect's spans itself; one more round collects them.
    mask_analysis::update(&mut f.app, &f.ctx);
    drive(&mut f.app, &f.ctx);
}

fn frame(project: &ct_model::Project, masks: &BackgroundMasks) -> Result<Vec<u8>, String> {
    ct_engine::export::render_frame_with_masks(
        project,
        Time::from_millis(200),
        [64, 32],
        ct_engine::export::OutputFit::Contain,
        None,
        &std::sync::atomic::AtomicBool::new(false),
        masks,
    )
    .map_err(|error| error.to_string())
}

#[test]
fn the_effect_computes_its_mask_and_follows_trims() {
    let backend = backend(None);
    let mut f = fixture(&backend, Some(MODEL));
    assert_eq!(
        mask_analysis::clip_status(&f.app, f.clip),
        ClipMask::Waiting,
        "no effect yet: nothing runs, the status is only asked for"
    );
    enable(&mut f);
    let undo = f.app.doc.editor.undo_id();
    settle(&mut f);
    assert_eq!(mask_analysis::clip_status(&f.app, f.clip), ClipMask::Ready);
    assert_eq!(backend.calls.load(Ordering::SeqCst), usize::from(FRAMES));
    assert_eq!(f.app.doc.editor.undo_id(), undo, "analysis is no edit");

    // Frame export and render: with the finished masks, and refused without them.
    let project = f.app.root_project().clone();
    let bindings = f.app.mask_analysis.masks().bindings();
    assert_eq!(bindings.len(), 1);
    let masked = BackgroundMasks::new(bindings).unwrap();
    assert!(frame(&project, &masked).is_ok());
    assert!(frame(&project, &BackgroundMasks::none()).is_err());

    // Trimming the clip asks for its new span; the old mask stays usable.
    f.app.edit("trim", |p| {
        let at = p
            .timeline
            .find(f.clip)
            .ok_or(ct_model::EditError::NotFound)?;
        let clip = &mut p.timeline.tracks[at.track].clips[at.index];
        clip.source_in = Time::from_millis(200);
        clip.duration = Time::from_millis(400);
        Ok(())
    });
    settle(&mut f);
    assert_eq!(mask_analysis::clip_status(&f.app, f.clip), ClipMask::Ready);
    assert_eq!(f.app.mask_analysis.masks().bindings().len(), 2);
}

#[test]
fn cancel_stops_until_the_person_retries() {
    let (entered_tx, entered) = crossbeam_channel::bounded(1);
    let (release, release_rx) = crossbeam_channel::bounded(1);
    let backend = backend(Some((entered_tx, release_rx)));
    let mut f = fixture(&backend, Some(MODEL));
    f.app.state.selection = vec![f.clip];
    enable(&mut f);
    mask_analysis::update(&mut f.app, &f.ctx);
    entered.recv_timeout(WAIT).expect("analysis started");
    assert!(matches!(
        mask_analysis::clip_status(&f.app, f.clip),
        ClipMask::Running(_)
    ));
    assert!(FxCommand::CancelMasks.enabled(&f.app));
    FxCommand::CancelMasks.execute(&mut f.app);
    release.send(()).unwrap();
    settle(&mut f);
    assert_eq!(
        mask_analysis::clip_status(&f.app, f.clip),
        ClipMask::Failed(Failure::Cache(CacheFailure::Cancelled)),
        "not restarted by itself"
    );
    assert!(f.app.mask_analysis.masks().is_empty());
    assert!(FxCommand::RetryMask.enabled(&f.app));
    FxCommand::RetryMask.execute(&mut f.app);
    settle(&mut f);
    assert_eq!(mask_analysis::clip_status(&f.app, f.clip), ClipMask::Ready);
    assert!(!FxCommand::RetryMask.enabled(&f.app));
}

#[test]
fn the_status_names_a_missing_model_or_cache() {
    let backend = backend(None);
    let mut f = fixture(&backend, None);
    enable(&mut f);
    settle(&mut f);
    assert_eq!(
        mask_analysis::clip_status(&f.app, f.clip),
        ClipMask::NoModel
    );
    assert_eq!(backend.calls.load(Ordering::SeqCst), 0, "nothing ran");
    f.app.settings.background_removal_model = Some(f.dir.path().join("model.onnx"));
    std::fs::write(f.dir.path().join("model.onnx"), MODEL).unwrap();
    f.app.media.configure_cache(None);
    settle(&mut f);
    assert_eq!(
        mask_analysis::clip_status(&f.app, f.clip),
        ClipMask::NoCache
    );
    assert_eq!(backend.calls.load(Ordering::SeqCst), 0, "nothing ran");
    for failure in [
        Failure::NoModel,
        Failure::Stale,
        Failure::Cache(CacheFailure::Budget),
        Failure::Cache(CacheFailure::Cancelled),
        Failure::Cache(CacheFailure::WorkerFailed),
    ] {
        let text = failure.message();
        assert!(
            !text.is_empty() && !text.starts_with("fx-bgr-"),
            "{failure:?}"
        );
    }
}

#[test]
fn the_properties_offer_the_model_setup_by_name() {
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};
    if crate::isolated_ui_test::run() {
        return;
    }
    let backend = backend(None);
    let mut fixture = Some(fixture(&backend, None));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1600.0, 1000.0))
        .build_ui_state(
            move |ui, state: &mut Option<Fixture>| {
                if state.is_none() {
                    let mut f = fixture.take().unwrap();
                    enable(&mut f);
                    f.app.state.selection = vec![f.clip];
                    *state = Some(f);
                }
                state.as_mut().unwrap().app.show(ui);
            },
            None,
        );
    h.run_steps(4);
    h.get_by_label(&ct_i18n::tr("fx-bgr-status-no-model"));
    let setup = crate::actions::Action::BackgroundRemovalModel.label();
    let buttons = h.get_all_by_role_and_label(Role::Button, &setup).count();
    assert_eq!(buttons, 1, "one setup button, in the properties");
    h.get_by_role_and_label(Role::Button, &setup).scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &setup).click();
    h.run_steps(3);
    assert!(h.state().as_ref().unwrap().app.state.background_model.open);
    h.get_by_label(&ct_i18n::tr("bgr-model-title"));
}

/// The real model on a video of a person (set `CT_RVM_MODEL` to the model and
/// `CT_PERSON_VIDEO` to a video in which a person stands in front of a background):
/// the exported frame keeps the person over the green canvas. Writes the frame
/// without and with the effect side by side to
/// `target/ui-screens/v7-background-removal.png` for review.
#[test]
#[ignore = "needs CT_RVM_MODEL and CT_PERSON_VIDEO"]
fn the_pinned_model_keeps_the_person_in_an_exported_frame() {
    let model = PathBuf::from(std::env::var_os("CT_RVM_MODEL").expect("CT_RVM_MODEL"));
    let video = PathBuf::from(std::env::var_os("CT_PERSON_VIDEO").expect("CT_PERSON_VIDEO"));
    let dir = tempfile::tempdir().unwrap();
    let mut settings = tests::settings();
    settings.paths.recordings = Some(dir.path().join("recordings"));
    settings.paths.media_cache = Some(dir.path().join("cache"));
    settings.background_removal_model = Some(model);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, settings, None, None);
    app.import_files(vec![video.clone()]);
    let until = Instant::now() + WAIT;
    while app.media.is_busy() || app.media.is_settling() || app.media.entries().is_empty() {
        app.media.poll(&ctx);
        assert!(Instant::now() < until, "import did not settle");
        std::thread::sleep(Duration::from_millis(2));
    }
    app.adopt_imported_media();
    let info = app.root_project().media[0].info.clone();
    let size = [info.video[0].width, info.video[0].height];
    app.edit("canvas", |p| {
        p.settings.canvas = size;
        p.settings.background = [0, 200, 0, 255];
        Ok(())
    });
    let media = app.root_project().media[0].id;
    let clip = app.add_media_to_timeline(media, 0, Time::ZERO).unwrap();
    app.edit("name", |p| {
        let at = p.timeline.find(clip).ok_or(ct_model::EditError::NotFound)?;
        p.timeline.tracks[at.track].clips[at.index].name = Some("Person".into());
        Ok(())
    });
    let plain = app.root_project().clone();
    crate::ui::visual_fx::apply(
        &mut app,
        &[clip],
        FxPayload::Effect(FxKind::BackgroundRemoval),
    );
    let started = Instant::now();
    let until = Instant::now() + Duration::from_secs(600);
    loop {
        mask_analysis::update(&mut app, &ctx);
        if mask_analysis::clip_status(&app, clip) == ClipMask::Ready {
            break;
        }
        assert!(
            !matches!(mask_analysis::clip_status(&app, clip), ClipMask::Failed(_)),
            "{:?}",
            mask_analysis::clip_status(&app, clip)
        );
        assert!(Instant::now() < until, "analysis did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    eprintln!("analysis took {:.1} s", started.elapsed().as_secs_f64());
    let masks = BackgroundMasks::new(app.mask_analysis.masks().bindings()).unwrap();
    let at = Time::from_millis(800);
    let render = |project: &ct_model::Project| {
        ct_engine::export::render_frame_with_masks(
            project,
            at,
            size,
            ct_engine::export::OutputFit::Contain,
            None,
            &std::sync::atomic::AtomicBool::new(false),
            &masks,
        )
        .unwrap()
    };
    let before = render(&plain);
    let after = render(app.root_project());
    let (w, h) = (size[0] as usize, size[1] as usize);
    let px = |rgba: &[u8], x: usize, y: usize| {
        let i = (y * w + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    // A corner of the backdrop turns into the green canvas; the middle of the
    // person stays as it was.
    let corner = px(&after, w - 8, 8);
    assert!(corner[1] > 150 && corner[0] < 80, "backdrop {corner:?}");
    let middle = (w / 2, h * 3 / 4);
    assert_eq!(
        px(&after, middle.0, middle.1),
        px(&before, middle.0, middle.1)
    );
    let mut side = vec![0u8; w * 2 * h * 4];
    for y in 0..h {
        side[y * w * 8..y * w * 8 + w * 4].copy_from_slice(&before[y * w * 4..(y + 1) * w * 4]);
        side[y * w * 8 + w * 4..(y + 1) * w * 8]
            .copy_from_slice(&after[y * w * 4..(y + 1) * w * 4]);
    }
    // The project for the real-window check (tools/review_uia/background-removal.ps1).
    if let Some(project) = std::env::var_os("CT_V7_PROJECT").map(PathBuf::from) {
        app.root_project().save(&project).unwrap();
    }
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-screens");
    std::fs::create_dir_all(&out).unwrap();
    image::save_buffer(
        out.join("v7-background-removal.png"),
        &side,
        (w * 2) as u32,
        h as u32,
        image::ExtendedColorType::Rgba8,
    )
    .unwrap();
}
