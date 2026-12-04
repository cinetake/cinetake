//! B1 provenance case `imported-synthetic-on-4s-medium` through the actual app
//! route: imported synthetic media give segments asserted by the person who
//! confirms the review, and Confirm waits for that name.
use super::*;
use ct_model::provenance::{AssertedBy, Asserter, Provenance, ProvenanceStatus};

fn statement(reason: &str, kind: Asserter, name: &str) -> Option<Provenance> {
    Some(Provenance {
        status: ProvenanceStatus::Synthetic,
        reasons: vec![reason.into()],
        asserted_by: Some(AssertedBy {
            kind,
            name: name.into(),
        }),
        segments: None,
        segments_complete: None,
    })
}

fn placed(
    p: &mut Project,
    path: &std::path::Path,
    statement: Option<Provenance>,
    track: usize,
    start: i64,
    end: i64,
) {
    let id = p.new_media_id();
    let info = ct_media::probe(path).unwrap();
    let picture = !info.video.is_empty();
    p.media.push(ct_model::MediaItem {
        id,
        info,
        path: path.to_owned(),
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        cursor: None,
        provenance: statement,
    });
    let source = ClipSource::Media {
        media: id,
        video_stream: picture.then_some(0),
        audio_stream: (!picture).then_some(0),
    };
    let available = (!picture).then(|| Time::from_millis(6000));
    p.timeline
        .insert_clip(
            track,
            Clip::new(
                Time(start),
                Time(end - start),
                source,
                Time::ZERO,
                available,
            ),
        )
        .unwrap();
}

/// The B1 project: a 4 s range from 1.6 s at 30 FPS and 48 kHz, the chapter
/// points of `range-on-4s-medium`, a synthetic plate from 5 s to 6 s, a synthetic
/// voice from 3 s to 5 s and synthetic music on a muted track.
fn b1_project(root: &std::path::Path) -> Project {
    let mut p = Project::default();
    p.settings.canvas = [64, 48];
    p.settings.frame_rate = ct_model::FrameRate::FPS_30;
    p.timeline = ct_model::Timeline::with_tracks(3);
    let plate = root.join("plate.png");
    image::RgbaImage::from_pixel(64, 48, image::Rgba([40, 90, 200, 255]))
        .save(&plate)
        .unwrap();
    let (voice, music) = (root.join("voice.wav"), root.join("music.wav"));
    wave(&voice);
    wave(&music);
    placed(
        &mut p,
        &plate,
        statement("ai-image", Asserter::User, "Plan author"),
        2,
        3_528_000_000,
        4_233_600_000,
    );
    placed(
        &mut p,
        &voice,
        statement("ai-voice", Asserter::Generator, "Example Voice Generator"),
        0,
        2_116_800_000,
        3_528_000_000,
    );
    placed(
        &mut p,
        &music,
        statement("ai-music", Asserter::Generator, "Example Music Generator"),
        1,
        1_411_200_000,
        2_822_400_000,
    );
    p.timeline.tracks[1].muted = true;
    for (time, label) in [
        (564_480_000, "Before the range"),
        (2_145_024_000, "Setup"),
        (2_145_024_000, "Einrichtung"),
        (2_145_024_000, "Setup"),
        (2_822_400_000, ""),
        (3_386_880_000, "Export"),
        (3_951_360_000, "Excluded end"),
    ] {
        p.timeline.add_marker(Time(time), label);
    }
    p
}

#[test]
#[ignore = "explicit generated Windows GPU/codec and actual app route; no devices"]
fn imported_synthetic_media_give_confirmed_segments() {
    let base = std::env::var_os("CT_SCENE_TEST_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let root = tempfile::Builder::new()
        .prefix("ct-b1-provenance-")
        .tempdir_in(base)
        .unwrap()
        .keep();
    eprintln!("CT_SCENE_PACKAGE_TEST_ROOT={}", root.display());
    let store = root.join("renders");
    fs::create_dir(&store).unwrap();
    let destination = root.join("recording.scenepkg");
    let project = b1_project(&root);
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
                    app.state.timeline.range = Some((Time(1_128_960_000), Time(3_951_360_000)));
                    app.state.run(crate::actions::Action::ExportScenePackage);
                    app
                });
                app.show(ui);
            },
            None,
        );
    h.run_steps(3);
    assert!(a(&h).scene_package.open);
    am(&mut h).scene_package.form.store = Some(store.clone());
    am(&mut h).scene_package.form.initialize = true;
    am(&mut h).scene_package.form.marked_range = true;
    am(&mut h).scene_package.form.destination = Some(destination.clone());
    button(&mut h, "scene-package-prepare");
    prepared(&mut h);
    let ready = a(&h).scene_package.ready.as_ref().unwrap();
    assert_eq!(ready.presentation.video.frames, 120);
    assert_eq!(
        ready.presentation.synthetic_reasons,
        ["ai-image", "ai-voice"]
    );
    assert_eq!(ready.imported.len(), 2, "{:?}", ready.imported);

    let label = ct_i18n::tr("scene-package-reviewed");
    h.get_by_role_and_label(Role::CheckBox, &label)
        .scroll_to_me();
    h.run_steps(2);
    h.run_steps(1);
    h.render()
        .unwrap()
        .save(root.join("before-reviewed.png"))
        .unwrap();
    h.get_by_role_and_label(Role::CheckBox, &label).click();
    h.run_steps(2);
    h.render()
        .unwrap()
        .save(root.join("after-reviewed.png"))
        .unwrap();
    assert!(a(&h).scene_package.form.reviewed);
    // Without the confirming name, Confirm stays disabled and says why.
    h.get_by_label(&ct_i18n::tr("scene-package-confirmer-required"));
    let confirm = ct_i18n::tr("scene-package-publish");
    assert!(
        h.get_by_role_and_label(Role::Button, &confirm)
            .accesskit_node()
            .is_disabled()
    );
    let field = ct_i18n::tr("scene-package-confirmer");
    h.get_by_role_and_label(Role::TextInput, &field)
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, &field).focus();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, &field)
        .type_text("Recording author");
    h.run_steps(2);
    assert!(
        h.query_by_label(&ct_i18n::tr("scene-package-confirmer-required"))
            .is_none()
    );
    button(&mut h, "scene-package-publish");
    prepared(&mut h);
    assert_eq!(
        a(&h).scene_package.status,
        "scene-package-saved",
        "{:?}",
        a(&h).scene_package.error
    );
    let mut zip = zip::ZipArchive::new(fs::File::open(&destination).unwrap()).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    assert_eq!(
        manifest["media"][0]["provenance"],
        serde_json::json!({
            "status": "synthetic",
            "reasons": ["ai-image", "ai-voice"],
            "assertedBy": {"kind": "user", "name": "Recording author"},
            "segments": [
                {"stream": "video", "start": 2_399_040_000u64, "duration": 423_360_000u64, "reasons": ["ai-image"]},
                {"stream": 0, "start": 987_840_000u64, "duration": 1_411_200_000u64, "reasons": ["ai-voice"]}
            ]
        })
    );
    assert_eq!(manifest["disclosure"]["deepfake"], "unreviewed");
    eprintln!("CT_B1_PROVENANCE_PACKAGE={}", destination.display());
}
