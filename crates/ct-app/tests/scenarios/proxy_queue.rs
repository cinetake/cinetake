//! Explicit batch UI acceptance, starting from the archived original-API launcher baseline.
use super::*;
use ct_app::proxies::Profile;
use ct_media::{MediaWriter, RateControl, VideoSettings};
use ct_model::{FrameRate, MediaId, Project};
use egui::accesskit::{Role, Toggled};
use std::path::{Path, PathBuf};

const OPEN: &str = "Generate proxy batch…";
const TITLE: &str = "Generate preview proxies";
const START: &str = "Start proxy batch";
const NAMES: [&str; 3] = [
    "generated-batch-a.mkv",
    "generated-batch-b.mkv",
    "generated-batch-c.mkv",
];

fn generate(path: &Path, offset: u8) {
    let mut writer = MediaWriter::create(
        path,
        Some(&VideoSettings {
            encoder: "ffv1".into(),
            width: 64,
            height: 48,
            frame_rate: FrameRate::new(25, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        }),
        None,
        &[],
    )
    .unwrap();
    for value in [30_u8, 60, 90, 120, 150, 180] {
        writer
            .write_video(&[value, offset, 80, 255].repeat(64 * 48), 64, 48)
            .unwrap();
    }
    writer.finish().unwrap();
    let info = ct_media::probe(path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    assert!(!info.is_still_image);
}

struct Snapshot {
    project: Project,
    json: String,
    undo: Option<u64>,
    revision: u64,
    dirty: bool,
    generation: Vec<(MediaId, u64)>,
    sources: Vec<(PathBuf, Vec<u8>)>,
}

impl Snapshot {
    fn new(a: &EditorApp, paths: &[PathBuf]) -> Self {
        Self {
            project: a.root_project().clone(),
            json: a.root_project().to_json(None).unwrap(),
            undo: a.doc.editor.undo_id(),
            revision: a.doc.editor.revision(),
            dirty: a.doc.is_dirty(),
            generation: a
                .root_project()
                .media
                .iter()
                .map(|item| (item.id, a.media.get(item.id).unwrap().generation()))
                .collect(),
            sources: paths
                .iter()
                .map(|path| (path.clone(), std::fs::read(path).unwrap()))
                .collect(),
        }
    }

    fn unchanged(&self, a: &EditorApp) {
        assert_eq!(a.root_project(), &self.project);
        assert_eq!(a.root_project().to_json(None).unwrap(), self.json);
        assert_eq!(a.doc.editor.undo_id(), self.undo);
        assert_eq!(a.doc.editor.revision(), self.revision);
        assert_eq!(a.doc.is_dirty(), self.dirty);
        assert!(a.state.selected_media.is_none());
        assert!(a.state.selection.is_empty());
        for (id, generation) in &self.generation {
            assert_eq!(a.media.get(*id).unwrap().generation(), *generation);
        }
        for (path, bytes) in &self.sources {
            assert_eq!(&std::fs::read(path).unwrap(), bytes);
        }
    }
}

fn wait(
    h: &mut Harness<'static, Option<EditorApp>>,
    stage: &str,
    done: impl Fn(&EditorApp) -> bool,
) {
    let start = std::time::Instant::now();
    loop {
        h.step();
        if done(app(h)) {
            h.step();
            return;
        }
        assert!(start.elapsed().as_secs() < 20, "proxy batch stage: {stage}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn include(h: &mut Harness<'static, Option<EditorApp>>, index: usize) {
    h.get_by_role_and_label(Role::CheckBox, &format!("Include {}", NAMES[index]))
        .click();
    h.run_steps(3);
}

fn empty_picker(h: &Harness<'static, Option<EditorApp>>) {
    h.get_by_label(TITLE);
    for name in NAMES {
        let label = format!("Include {name}");
        let row = h.get_by_role_and_label(Role::CheckBox, &label);
        assert!(!row.accesskit_node().is_disabled());
        assert_eq!(row.accesskit_node().toggled(), Some(Toggled::False));
    }
    assert!(
        h.get_by_role_and_label(Role::Button, START)
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(
        h.get_by_label("720p").accesskit_node().toggled(),
        Some(Toggled::True)
    );
    for profile in ["360p", "1080p"] {
        assert_eq!(
            h.get_by_label(profile).accesskit_node().toggled(),
            Some(Toggled::False)
        );
    }
}

fn choose_profile(h: &mut Harness<'static, Option<EditorApp>>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
    for profile in ["360p", "720p", "1080p"] {
        let expected = if profile == label {
            Toggled::True
        } else {
            Toggled::False
        };
        assert_eq!(
            h.get_by_label(profile).accesskit_node().toggled(),
            Some(expected)
        );
    }
}

pub fn flow() {
    // All paths belong to this fixture. On panic the existing helper retains the
    // generated source/input bytes and reports the owned location for inspection.
    let directory = failure_artifacts::FailureArtifacts::new("ct-proxy-queue-ui-");
    let paths = NAMES.map(|name| directory.path().join(name));
    for (index, path) in paths.iter().enumerate() {
        generate(path, 40 + index as u8 * 30);
    }
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1800.0, 1100.0));
    h.run_idle();
    app(&mut h)
        .doc
        .checkpoint_recovery_in(&directory.path().join("autosave"))
        .unwrap();
    app(&mut h).state.library.root = Some(directory.path().join("library"));
    app(&mut h)
        .media
        .configure_cache(Some(ct_app::media_cache::CacheConfig {
            directory: directory.path().join("cache"),
            max_bytes: 32 * 1024 * 1024,
        }));
    app(&mut h).import_files(paths.to_vec());
    wait(&mut h, "owned generated imports", |a| {
        a.root_project().media.len() == 3 && !a.media.is_busy() && !a.media.is_settling()
    });
    app(&mut h).state.selected_media = None;
    app(&mut h).state.selection.clear();
    h.run_steps(3);
    let ids = paths.each_ref().map(|path| {
        app(&mut h)
            .root_project()
            .media
            .iter()
            .find(|item| item.path == *path)
            .unwrap()
            .id
    });
    for id in ids {
        let a = app(&mut h);
        assert!(a.media.proxy_request(a.doc.instance_id(), id).is_some());
        assert_eq!(a.proxies.ready_streams(id), 0);
    }
    assert!(!app(&mut h).proxies.busy());
    let before = Snapshot::new(app(&mut h), &paths);
    std::fs::write(directory.path().join("original-project.json"), &before.json).unwrap();

    // INTENDED ORIGINAL-PRODUCTION RED. This exact lookup is deliberately before
    // every new-dialog/queue assertion below. Missing UI must fail at runtime.
    let open = h.query_by_role_and_label(Role::Button, OPEN);
    assert!(open.is_some(), "E19_QUEUE_BASELINE_MISSING_CONTROL: {OPEN}");
    let open = open.unwrap();
    assert!(
        !open.accesskit_node().is_disabled(),
        "batch launcher does not require single-media selection"
    );
    open.click();
    h.run_steps(3);

    // DOWNSTREAM POSITIVE ACCEPTANCE: none of these are credited as independent
    // original-production failures when the first missing-control assertion fires.
    empty_picker(&h);
    before.unchanged(app(&mut h));
    assert!(!app(&mut h).proxies.busy());
    include(&mut h, 0);
    include(&mut h, 2);
    choose_profile(&mut h, "360p");
    assert!(
        !h.get_by_role_and_label(Role::Button, START)
            .accesskit_node()
            .is_disabled()
    );
    before.unchanged(app(&mut h));
    assert!(
        !app(&mut h).proxies.busy(),
        "editing the picker cannot launch native work"
    );
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(3);
    assert!(h.query_by_label(TITLE).is_none());
    before.unchanged(app(&mut h));
    for id in ids {
        assert_eq!(app(&mut h).proxies.ready_streams(id), 0);
    }

    // Reopening creates a fresh explicit selection; a cancelled draft is not a
    // future authorization to process its sources.
    h.get_by_role_and_label(Role::Button, OPEN).click();
    h.run_steps(3);
    empty_picker(&h);
    include(&mut h, 0);
    include(&mut h, 2);
    choose_profile(&mut h, "360p");
    h.get_by_role_and_label(Role::Button, START).click();
    wait(&mut h, "first selected source batch", |a| {
        !a.proxies.busy()
            && a.proxies.ready_streams(ids[0]) == 1
            && a.proxies.ready_streams(ids[2]) == 1
    });
    for id in [ids[0], ids[2]] {
        assert_eq!(app(&mut h).proxies.profile(id), Some(Profile::P360));
        assert!(app(&mut h).proxies.enabled(id));
    }
    assert_eq!(
        app(&mut h).proxies.ready_streams(ids[1]),
        0,
        "unselected distinct source stays original"
    );
    before.unchanged(app(&mut h));
    let report_context = h.ctx.clone();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&report_context, Some(language));
        h.run_steps(3);
        h.get_by_label(&ct_i18n::tr("proxy-batch-finished"));
        screenshot(&mut h, &format!("phase13-proxy-batch-report-{suffix}"));
    }
    app(&mut h).set_language(&report_context, Some(Language::English));
    h.run_steps(3);

    // The launcher has one ordinary command identity and remains usable without
    // a selected tile. No proposed Command enum variant is needed to compile.
    let all = ct_app::palette_commands::all();
    let commands: Vec<_> = all
        .iter()
        .filter(|command| command.stable_id() == "media.proxy.batch")
        .collect();
    assert_eq!(commands.len(), 1);
    assert!(commands[0].enabled(app(&mut h)));
    assert_eq!(
        all.iter()
            .filter(|command| command.stable_id() == "media.proxy.batch-cancel")
            .count(),
        1
    );
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(&mut h).state.palette.as_mut().unwrap().query = OPEN.into();
    h.run_idle();
    super::palette_canvas_media::palette_row(&h, OPEN).click();
    h.run_steps(3);
    empty_picker(&h);
    include(&mut h, 1);
    choose_profile(&mut h, "1080p");
    h.get_by_role_and_label(Role::Button, START).click();
    wait(&mut h, "second batch", |a| {
        !a.proxies.busy() && a.proxies.ready_streams(ids[1]) == 1
    });
    assert_eq!(app(&mut h).proxies.profile(ids[1]), Some(Profile::P1080));
    for id in [ids[0], ids[2]] {
        assert_eq!(app(&mut h).proxies.profile(id), Some(Profile::P360));
    }
    before.unchanged(app(&mut h));

    h.get_by_role_and_label(Role::Button, OPEN).click();
    h.run_steps(3);
    empty_picker(&h);
    include(&mut h, 0);
    h.get_by_role_and_label(Role::Button, START).click();
    wait(&mut h, "default 720p replacement", |a| {
        !a.proxies.busy() && a.proxies.profile(ids[0]) == Some(Profile::P720)
    });
    assert_eq!(app(&mut h).proxies.profile(ids[1]), Some(Profile::P1080));
    assert_eq!(app(&mut h).proxies.profile(ids[2]), Some(Profile::P360));
    before.unchanged(app(&mut h));
    // Additive positive locale/layout acceptance; the original launcher RED and
    // its installed source snapshot remain archived separately.
    h.get_by_label("Hide proxy batch").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, OPEN).click();
    h.run_steps(3);
    empty_picker(&h);
    include(&mut h, 0);
    include(&mut h, 2);
    choose_profile(&mut h, "360p");
    let ctx = h.ctx.clone();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("proxy-batch-start"));
        screenshot(&mut h, &format!("phase13-proxy-batch-picker-{suffix}"));
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(3);
    before.unchanged(app(&mut h));
    assert!(!app(&mut h).proxies.busy());
    drop(h);
    directory.close().unwrap();
}
