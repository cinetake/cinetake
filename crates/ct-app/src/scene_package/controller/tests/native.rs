//! Explicit generated Windows app acceptance; no capture, microphone or native output.
use super::*;
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    time::{Duration, Instant},
};

type H = Harness<'static, Option<EditorApp>>;
fn a(h: &H) -> &EditorApp {
    h.state().as_ref().unwrap()
}
fn am(h: &mut H) -> &mut EditorApp {
    h.state_mut().as_mut().unwrap()
}
fn button(h: &mut H, key: &str) {
    // Adopt programmatic model/open changes into the real widget tree first.
    h.run_steps(3);
    eprintln!("B1_UI_ACTION {key}");
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_steps(2);
    let node = h.get_by_role_and_label(Role::Button, &label);
    eprintln!("B1_UI_BOUNDS {key} {:?}", node.rect());
    assert!(!node.accesskit_node().is_disabled(), "enabled {key}");
    node.click();
    h.run_steps(2);
}
fn until(h: &mut H, mut condition: impl FnMut(&H) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(45);
    while !condition(h) {
        h.run_steps(1);
        assert!(
            Instant::now() < deadline,
            "B1 worker/UI timeout: {} {:?}, open={}, busy={}, ready={}, preview_error={:?}, preview={:?}",
            a(h).scene_package.status,
            a(h).scene_package.error,
            a(h).scene_package.open,
            a(h).scene_package.is_busy(),
            a(h).scene_package.ready.is_some(),
            a(h).scene_package.preview.as_ref().and_then(|p| p.error()),
            a(h).scene_package.preview.as_ref().map(|p| p.diagnostic()),
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn prepared(h: &mut H) {
    until(h, |h| !a(h).scene_package.is_busy());
    assert!(
        a(h).scene_package.ready.is_some(),
        "{} {:?}",
        a(h).scene_package.status,
        a(h).scene_package.error
    );
    // The app polls once more after painting. A finished model result may belong
    // to the next accessibility tree; paint it before querying its new controls.
    h.run_steps(3);
}
fn wave(path: &std::path::Path) -> Vec<u8> {
    let samples = (0..288_000)
        .map(|n| ((n as f64 * std::f64::consts::TAU * 500.0 / 48_000.0).sin() * 5000.0) as i16)
        .collect::<Vec<_>>();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + samples.len() as u32 * 2).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend_from_slice(&48_000u32.to_le_bytes());
    bytes.extend_from_slice(&96_000u32.to_le_bytes());
    bytes.extend_from_slice(b"\x02\0\x10\0data");
    bytes.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(path, &bytes).unwrap();
    bytes
}
fn project(source: &std::path::Path) -> Project {
    let mut p = Project::default();
    p.settings.canvas = [64, 48];
    p.timeline = ct_model::Timeline::with_tracks(3);
    let duration = Time::from_millis(4500);
    let parent = source.parent().unwrap();
    for (name, pixel) in [
        ("private.png", [220, 30, 15, 255]),
        ("unused.png", [20, 250, 100, 255]),
    ] {
        let path = parent.join(name);
        image::RgbaImage::from_pixel(64, 48, image::Rgba(pixel))
            .save(&path)
            .unwrap();
        let id = p.new_media_id();
        p.media.push(ct_model::MediaItem {
            id,
            info: ct_media::probe(&path).unwrap(),
            path,
            name: name.into(),
            cursor: None,
            provenance: None,
        });
        if name == "private.png" {
            p.timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        duration,
                        ClipSource::Media {
                            media: id,
                            video_stream: Some(0),
                            audio_stream: None,
                        },
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap();
        }
    }
    let media = p.new_media_id();
    p.media.push(ct_model::MediaItem {
        id: media,
        path: source.to_owned(),
        name: "private source not in package".into(),
        cursor: None,
        info: ct_media::probe(source).unwrap(),
        provenance: None,
    });
    // Visual tracks draw bottom-up: this authored black cover hides the actual
    // private image, while the unused second image is never evaluated.
    p.timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                duration,
                ClipSource::Color([0, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p.timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                duration,
                ClipSource::Media {
                    media,
                    video_stream: None,
                    audio_stream: Some(0),
                },
                Time::ZERO,
                Some(Time::from_millis(6000)),
            ),
        )
        .unwrap();
    p.timeline
        .add_marker(Time(352_800_001), "A <literal> & chapter");
    p.timeline.add_marker(Time(352_800_001), "B");
    p.timeline
        .add_marker(Time::from_millis(1126), "excluded end point");
    // Literal compatible B1 contract case: point-at-range-start, 30 FPS,
    // marked root [2 s,4 s), starts 0/1 s, exact presented duration 2 s.
    p.timeline.add_marker(Time::from_millis(2000), "Start");
    p.timeline.add_marker(Time::from_millis(3000), "Middle");
    p.timeline
        .add_marker(Time::from_millis(4000), "Excluded normative end");
    p.timeline.captions.add(
        Time::from_millis(350),
        Time::from_millis(950),
        "Manual <caption> & text".into(),
    );
    p
}
fn audio_rms(path: &std::path::Path) -> f64 {
    let mut decoder = ct_media::AudioDecoder::open(path, Some(1), 48_000, 2).unwrap();
    let (mut count, mut sum) = (0u64, 0.0f64);
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        for v in chunk.samples {
            assert!(v.is_finite());
            sum += f64::from(v).powi(2);
            count += 1;
        }
    }
    assert!(count > 0);
    (sum / count as f64).sqrt()
}

#[test]
#[ignore = "explicit generated Windows GPU/codec and actual app route; no devices"]
fn actual_prepare_review_publish_reuse_mute_undo_and_reopen() {
    let base = std::env::var_os("CT_SCENE_TEST_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let root = tempfile::Builder::new()
        .prefix("ct-b1-app-")
        .tempdir_in(base)
        .unwrap()
        .keep();
    eprintln!("CT_SCENE_PACKAGE_TEST_ROOT={}", root.display());
    let source = root.join("source.wav");
    let original = wave(&source);
    let store = root.join("renders");
    fs::create_dir(&store).unwrap();
    let save = root.join("authored.ctproj");
    let destination = root.join("recording.scenepkg");
    let occupied = root.join("occupied.scenepkg");
    fs::write(&occupied, b"keep old output").unwrap();
    let project = project(&source);
    let initial_project = project.clone();
    let originals = ["private.png", "unused.png"]
        .map(|name| (root.join(name), fs::read(root.join(name)).unwrap()));
    let selected_store = store.clone();
    let saved = save.clone();
    let selected_output = occupied.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 1100.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        Settings {
                            language: Some(ct_i18n::Language::English),
                            ..Default::default()
                        },
                        None,
                        None,
                    );
                    app.doc = Document::new(project.clone(), None);
                    app.doc.save_as(&saved).unwrap();
                    app.state.timeline.range =
                        Some((Time::from_millis(321), Time::from_millis(1126)));
                    app.state.run(crate::actions::Action::ExportScenePackage);
                    app.scene_package.form.store = Some(selected_store.clone());
                    app.scene_package.form.destination = Some(selected_output.clone());
                    app
                });
                app.show(ui);
            },
            None,
        );
    h.run_steps(3);
    assert!(a(&h).scene_package.open);
    // Configure explicit owned picker results, not a claim about native dialogs.
    am(&mut h).scene_package.form.store = Some(store.clone());
    am(&mut h).scene_package.form.initialize = true;
    am(&mut h).scene_package.form.destination = Some(occupied.clone());
    let (revision, undo, owner, path, settings, snapshot) = (
        a(&h).doc.editor.revision(),
        a(&h).doc.editor.undo_id(),
        a(&h).doc.editor.owner(),
        a(&h).doc.path.clone(),
        a(&h).settings.clone(),
        a(&h).root_project().clone(),
    );
    let saved_bytes = fs::read(&save).unwrap();
    button(&mut h, "scene-package-prepare");
    prepared(&mut h);
    let ready = a(&h).scene_package.ready.as_ref().unwrap();
    assert!(!ready.reused);
    assert_eq!(ready.presentation.video.frames, 25);
    assert_eq!(ready.presentation.audio.presented_samples, 38_640);
    assert_eq!(ready.presentation.video.end, Time(588_000_000));
    assert_eq!(ready.presentation.audio.end, Time(568_008_000));
    assert_eq!(ready.chapters().len(), 1);
    assert_eq!(ready.chapters()[0].start, Time(126_302_401));
    assert_eq!(ready.chapters()[0].title, "A <literal> & chapter · B");
    let first_hash = ready.artifact.sha256();
    let first_mp4 = ready.artifact.path().to_owned();
    let mut decoder = ct_media::VideoDecoder::open(&first_mp4, Some(0)).unwrap();
    let frame = decoder.next_frame().unwrap().unwrap();
    assert_eq!((frame.width, frame.height), (64, 48));
    for actual in &frame.rgba[..3] {
        assert!(
            *actual <= 4,
            "authored redaction corner must be black, got {actual}"
        );
    }
    drop(decoder);
    assert!(audio_rms(&first_mp4) > 0.02);
    h.render()
        .unwrap()
        .save(root.join("prepared-review.png"))
        .unwrap();
    button(&mut h, "scene-package-preview");
    assert!(
        a(&h).scene_package.preview.is_some(),
        "visible Review button must create its owned preview; status={} error={:?}",
        a(&h).scene_package.status,
        a(&h).scene_package.error
    );
    until(&mut h, |h| {
        a(h).scene_package
            .preview
            .as_ref()
            .is_some_and(|p| p.texture().is_some())
    });
    assert!(
        !a(&h)
            .scene_package
            .preview
            .as_ref()
            .unwrap()
            .sound_enabled()
    );
    button(&mut h, "scene-package-play");
    let preview = a(&h).scene_package.preview.as_ref().unwrap();
    assert!(
        preview.is_playing() || preview.position() > Time::ZERO,
        "actual Play control must start or advance playback: {}",
        preview.diagnostic()
    );
    button(&mut h, "scene-package-pause");
    assert!(
        !a(&h)
            .scene_package
            .preview
            .as_ref()
            .unwrap()
            .sound_enabled()
    );
    h.run_steps(3);
    h.render()
        .unwrap()
        .save(root.join("outgoing-review.png"))
        .unwrap();
    am(&mut h).scene_package.form.rights.license_attached = true;
    am(&mut h).scene_package.form.license_text = "Author’s exact license\r\n<b>literal</b>".into();
    h.get_by_role_and_label(Role::TextInput, &ct_i18n::tr("scene-package-name"))
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, &ct_i18n::tr("scene-package-name"))
        .focus();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, &ct_i18n::tr("scene-package-name"))
        .type_text(" — <literal> & title");
    h.run_steps(2);
    let title = a(&h).scene_package.form.title.clone();
    assert!(title.contains("<literal> & title"));
    let label = ct_i18n::tr("scene-package-reviewed");
    h.get_by_role_and_label(Role::CheckBox, &label)
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::CheckBox, &label).click();
    h.run_steps(2);
    assert!(a(&h).scene_package.form.reviewed);
    button(&mut h, "scene-package-publish");
    prepared(&mut h);
    assert_eq!(a(&h).scene_package.status, "scene-package-failed");
    assert_eq!(fs::read(&occupied).unwrap(), b"keep old output");
    am(&mut h).scene_package.form.destination = Some(destination.clone());
    button(&mut h, "scene-package-publish");
    prepared(&mut h);
    assert_eq!(
        a(&h).scene_package.status,
        "scene-package-saved",
        "{:?}",
        a(&h).scene_package.error
    );
    let mut zip = zip::ZipArchive::new(fs::File::open(&destination).unwrap()).unwrap();
    assert_eq!(zip.len(), 3);
    let mut mp4 = Vec::new();
    zip.by_name("media/recording.mp4")
        .unwrap()
        .read_to_end(&mut mp4)
        .unwrap();
    assert_eq!(&Sha256::digest(&mp4)[..], &first_hash);
    let mut license = String::new();
    zip.by_name("licenses/recording.txt")
        .unwrap()
        .read_to_string(&mut license)
        .unwrap();
    assert_eq!(license, "Author’s exact license\r\n<b>literal</b>");
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    assert_eq!(
        manifest["recording"]["chapters"][0]["start"],
        126_302_401u64
    );
    assert_eq!(manifest["media"][0]["duration"], 588_000_000u64);
    assert_eq!(manifest["media"][0]["provenance"]["status"], "unknown");
    assert_eq!(manifest["recording"]["title"], title);
    assert_eq!(manifest["disclosure"]["deepfake"], "unreviewed");
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(fs::read(&save).unwrap(), saved_bytes);
    assert_eq!(a(&h).root_project(), &snapshot);
    assert_eq!(a(&h).doc.editor.revision(), revision);
    assert_eq!(a(&h).doc.editor.undo_id(), undo);
    assert_eq!(a(&h).doc.editor.owner(), owner);
    assert_eq!(a(&h).doc.path, path);
    assert_eq!(a(&h).settings, settings);
    assert!(!a(&h).doc.is_dirty());
    button(&mut h, "batch-close");
    am(&mut h)
        .edit("Mute source track", |p| {
            p.timeline.tracks[2].muted = true;
            Ok(())
        })
        .unwrap();
    open(am(&mut h));
    am(&mut h).scene_package.form.store = Some(store.clone());
    button(&mut h, "scene-package-prepare");
    prepared(&mut h);
    assert!(!a(&h).scene_package.ready.as_ref().unwrap().reused);
    assert!(audio_rms(a(&h).scene_package.ready.as_ref().unwrap().artifact.path()) < 1e-8);
    let muted = root.join("redacted-muted.scenepkg");
    am(&mut h).scene_package.form.destination = Some(muted.clone());
    h.get_by_role_and_label(Role::CheckBox, &label)
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::CheckBox, &label).click();
    h.run_steps(2);
    button(&mut h, "scene-package-publish");
    prepared(&mut h);
    assert_eq!(
        a(&h).scene_package.status,
        "scene-package-saved",
        "{:?}",
        a(&h).scene_package.error
    );
    let zip_muted = zip::ZipArchive::new(fs::File::open(muted).unwrap()).unwrap();
    assert_eq!(zip_muted.len(), 2);
    button(&mut h, "batch-close");
    assert!(am(&mut h).doc.editor.undo());
    open(am(&mut h));
    am(&mut h).scene_package.form.store = Some(store.clone());
    button(&mut h, "scene-package-prepare");
    prepared(&mut h);
    assert!(a(&h).scene_package.ready.as_ref().unwrap().reused);
    assert_eq!(
        a(&h)
            .scene_package
            .ready
            .as_ref()
            .unwrap()
            .artifact
            .sha256(),
        first_hash
    );
    button(&mut h, "batch-close");
    am(&mut h).doc = Document::open(&save).unwrap();
    assert_eq!(
        am(&mut h).root_project().to_json(None).unwrap(),
        initial_project.to_json(None).unwrap()
    );
    open(am(&mut h));
    am(&mut h).scene_package.form.store = Some(store.clone());
    button(&mut h, "scene-package-prepare");
    prepared(&mut h);
    assert!(a(&h).scene_package.ready.as_ref().unwrap().reused);
    assert_eq!(
        a(&h)
            .scene_package
            .ready
            .as_ref()
            .unwrap()
            .artifact
            .sha256(),
        first_hash
    );
    button(&mut h, "batch-close");
    am(&mut h).state.timeline.range = Some((Time::from_millis(2000), Time::from_millis(4000)));
    open(am(&mut h));
    am(&mut h).scene_package.form.store = Some(store);
    am(&mut h).scene_package.form.destination = Some(root.join("point-at-range-start.scenepkg"));
    button(&mut h, "scene-package-prepare");
    prepared(&mut h);
    let ready = a(&h).scene_package.ready.as_ref().unwrap();
    assert_eq!(ready.presentation.video.frames, 60);
    assert_eq!(ready.presentation.audio.presented_samples, 96000);
    assert_eq!(ready.presentation.end, Time(1_411_200_000));
    assert_eq!(ready.chapters().len(), 2);
    assert_eq!(ready.chapters()[0].start, Time::ZERO);
    assert_eq!(ready.chapters()[0].title, "Start");
    assert_eq!(ready.chapters()[1].start, Time(705_600_000));
    assert_eq!(ready.chapters()[1].title, "Middle");
    h.get_by_role_and_label(Role::CheckBox, &label)
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::CheckBox, &label).click();
    h.run_steps(2);
    button(&mut h, "scene-package-publish");
    prepared(&mut h);
    assert_eq!(
        a(&h).scene_package.status,
        "scene-package-saved",
        "{:?}",
        a(&h).scene_package.error
    );
    button(&mut h, "batch-close");
    fs::write(
        root.join("manifest-observed.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    assert_eq!(fs::read(source).unwrap(), original);
    assert_eq!(fs::read(save).unwrap(), saved_bytes);
    for (path, bytes) in originals {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

mod provenance;
