use super::*;
use crate::{actions::Action, document::Document, settings::Settings};
use ct_model::{Clip, ClipSource, Project};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

fn fixture() -> (EditorApp, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        },
        None,
        None,
    );
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([40, 90, 20, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    (app, ctx)
}
fn source() -> Value {
    json!({
        "format":"scene-package","version":"1.0","kind":"shotlist",
        "id":"pkg_original","createdAt":"2026-11-11T10:00:00Z",
        "generator":{"name":"Generated owned shotlist fixture","version":"1"},
        "requiredFeatures":[],"optionalFeatures":[],
        "origin":{"projectRef":"project_a","revision":"7"},
        "canvas":{"width":160,"height":90,"frameRate":{"num":30,"den":1},"sampleRate":48000},
        "files":[],"shots":[
          {"id":"second","order":2,"revision":"1","title":"Second","instruction":"Close the project."},
          {"id":"first","order":1,"revision":"1","title":"<b>Literal</b>","instruction":"Open <script> literally.\r\nNext line.","narrationText":"Read this text.","targetDuration":705600001}
        ]
    })
}
fn write_package(path: &Path, raw: &Value) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    archive
        .start_file(
            "manifest.json",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
    archive
        .write_all(&serde_json::to_vec(raw).unwrap())
        .unwrap();
    let bytes = archive.finish().unwrap().into_inner();
    fs::write(path, &bytes).unwrap();
    bytes
}
fn wait(app: &mut EditorApp, ctx: &egui::Context) {
    let deadline = Instant::now() + Duration::from_secs(12);
    while app.shotlist.is_busy() {
        update(app, ctx);
        assert!(
            Instant::now() < deadline,
            "{} {:?}",
            app.shotlist.status,
            app.shotlist.report
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn import(app: &mut EditorApp, ctx: &egui::Context, path: &Path) {
    open(app);
    select_path(app, path.into());
    analyze(app, ctx);
    wait(app, ctx);
}

#[test]
fn confirmed_guide_updates_are_read_only_noops_and_separate_projects_stay_separate() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.scenepkg");
    let mut raw = source();
    let original_bytes = write_package(&first, &raw);
    let (mut app, ctx) = fixture();
    let save = dir.path().join("original.ctproj");
    app.doc.save_as(&save).unwrap();
    let saved = fs::read(&save).unwrap();
    let project = app.root_project().clone();
    let revision = app.doc.editor.revision();
    let owner = app.doc.editor.owner();
    let undo = app.doc.editor.undo_id();
    let settings = app.settings.clone();
    import(&mut app, &ctx, &first);
    assert!(
        app.shotlist.candidate.is_some(),
        "{:?}",
        app.shotlist.report
    );
    assert!(app.shotlist.guides.is_empty());
    confirm(&mut app, &ctx);
    wait(&mut app, &ctx);
    assert_eq!(app.shotlist.status, "shotlist-adopted");
    assert_eq!(
        app.shotlist
            .active()
            .unwrap()
            .guide
            .selected_shot()
            .unwrap()
            .id,
        "first"
    );
    assert_eq!(
        app.shotlist
            .active()
            .unwrap()
            .guide
            .selected_shot()
            .unwrap()
            .target_duration,
        Some(Time(705600001))
    );
    app.shotlist.guides[0].guide.select("second");
    raw["id"] = "pkg_same_content".into();
    let same = dir.path().join("same.scenepkg");
    write_package(&same, &raw);
    import(&mut app, &ctx, &same);
    assert_eq!(app.shotlist.status, "shotlist-no-change");
    assert!(app.shotlist.candidate.is_none());
    assert_eq!(
        app.shotlist.active().unwrap().guide.manifest().package_id,
        "pkg_original"
    );
    assert_eq!(
        app.shotlist
            .active()
            .unwrap()
            .guide
            .selected_shot()
            .unwrap()
            .id,
        "second"
    );
    raw["origin"]["revision"] = "opaque-new".into();
    raw["shots"][0]["instruction"] = "Changed content".into();
    let bad = dir.path().join("bad-update.scenepkg");
    write_package(&bad, &raw);
    import(&mut app, &ctx, &bad);
    assert_eq!(app.shotlist.status, "shotlist-refused");
    assert_eq!(
        app.shotlist.active().unwrap().guide.manifest().revision,
        "7"
    );
    raw["shots"][0]["revision"] = "not-numeric".into();
    let update_path = dir.path().join("update.scenepkg");
    write_package(&update_path, &raw);
    import(&mut app, &ctx, &update_path);
    assert!(app.shotlist.candidate.is_some());
    assert_eq!(
        app.shotlist.active().unwrap().guide.manifest().revision,
        "7"
    );
    confirm(&mut app, &ctx);
    wait(&mut app, &ctx);
    assert_eq!(
        app.shotlist.active().unwrap().guide.manifest().revision,
        "opaque-new"
    );
    assert_eq!(
        app.shotlist
            .active()
            .unwrap()
            .guide
            .selected_shot()
            .unwrap()
            .id,
        "second"
    );
    raw["origin"]["projectRef"] = "project_b".into();
    let other = dir.path().join("separate.scenepkg");
    write_package(&other, &raw);
    import(&mut app, &ctx, &other);
    confirm(&mut app, &ctx);
    wait(&mut app, &ctx);
    assert_eq!(app.shotlist.guides.len(), 2);
    assert_eq!(
        app.shotlist.guides[0].guide.manifest().project_ref,
        "project_a"
    );
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.doc.editor.revision(), revision);
    assert_eq!(app.doc.editor.owner(), owner);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(app.settings, settings);
    assert!(!app.doc.is_dirty());
    assert_eq!(fs::read(&save).unwrap(), saved);
    assert_eq!(fs::read(&first).unwrap(), original_bytes);
}

#[test]
fn candidate_selection_transitions_and_equal_numbered_owners_cannot_confirm() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("owned.scenepkg");
    write_package(&path, &source());
    let (mut app, ctx) = fixture();
    import(&mut app, &ctx, &path);
    assert!(app.shotlist.candidate.is_some());
    selection_changed(&mut app);
    selection_changed(&mut app);
    confirm(&mut app, &ctx);
    assert!(app.shotlist.candidate.is_none());
    assert!(app.shotlist.guides.is_empty());
    import(&mut app, &ctx, &path);
    let owner = app.doc.editor.owner();
    let revision = app.doc.editor.revision();
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(app.doc.editor.revision(), revision);
    assert_ne!(owner, app.doc.editor.owner());
    confirm(&mut app, &ctx);
    assert!(app.shotlist.guides.is_empty());
    assert!(!app.shotlist.open);
}

#[test]
fn accepted_guide_survives_ordinary_edit_undo_and_hiding_but_not_document_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("owned.scenepkg");
    write_package(&path, &source());
    let (mut app, ctx) = fixture();
    import(&mut app, &ctx, &path);
    confirm(&mut app, &ctx);
    wait(&mut app, &ctx);
    close(&mut app);
    app.doc
        .editor
        .apply_edit("ordinary edit", |p| {
            p.timeline.tracks[0].name = Some("Renamed".into());
            Ok(())
        })
        .unwrap();
    update(&mut app, &ctx);
    assert_eq!(app.shotlist.guides.len(), 1);
    app.doc.editor.undo();
    update(&mut app, &ctx);
    assert_eq!(app.shotlist.guides.len(), 1);
    open(&mut app);
    assert!(app.shotlist.open);
    app.doc = Document::new(Project::default(), None);
    open(&mut app);
    assert!(app.shotlist.guides.is_empty());
}

#[test]
fn cancel_close_retains_the_worker_until_retirement_and_never_adopts_a_late_result() {
    let (mut app, ctx) = fixture();
    open(&mut app);
    app.shotlist.stamp = Some(Stamp::capture(&app));
    let (tx, rx) = std::sync::mpsc::channel();
    let signal = Arc::new(AtomicBool::new(false));
    app.shotlist.worker = Some(Worker {
        cancel: signal.clone(),
        thread: Some(std::thread::spawn(move || {
            rx.recv().unwrap();
            Outcome::Read(Err(Report::blocked(Issue::refusal(
                "CANCELLED",
                "",
                "Held cancellation",
            ))))
        })),
    });
    close(&mut app);
    assert!(signal.load(Ordering::Acquire));
    assert!(app.shotlist.is_busy());
    assert!(!can_open(&app));
    tx.send(()).unwrap();
    wait(&mut app, &ctx);
    assert!(app.shotlist.guides.is_empty());
    assert!(can_open(&app));
}

#[test]
#[ignore = "requires the five frozen reviewed B3 packages in CT_SHOTLIST_FIXTURES"]
fn reviewed_external_b3_inputs_admit_without_media_decode_and_keep_refused_update() {
    let root = PathBuf::from(
        std::env::var_os("CT_SHOTLIST_FIXTURES").expect("explicit owned fixture directory"),
    );
    for name in [
        "shotlist-b3-text",
        "shotlist-b3-undecodable-still",
        "shotlist-b3-r7",
        "shotlist-b3-r8",
        "shotlist-b3-r9",
    ] {
        let path = root.join(format!("{name}.scenepkg"));
        let bytes = fs::read(&path).unwrap();
        let admitted = archive::read(&path, &AtomicBool::new(false), |_| {})
            .unwrap_or_else(|report| panic!("{name}: {report:?}"));
        assert!(admitted.manifest.report.accepted);
        assert!(!admitted.manifest.report.not_performed.is_empty());
        admitted.verify(&AtomicBool::new(false)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        if name.ends_with("text") {
            assert!(
                admitted
                    .manifest
                    .shots
                    .iter()
                    .any(|s| s.title.contains("<script>"))
            );
            assert!(
                admitted
                    .manifest
                    .shots
                    .iter()
                    .any(|s| s.instruction.chars().count() == 2105)
            );
        }
    }
    let (mut app, ctx) = fixture();
    import(&mut app, &ctx, &root.join("shotlist-b3-r7.scenepkg"));
    confirm(&mut app, &ctx);
    wait(&mut app, &ctx);
    let previous = app.shotlist.active().unwrap().guide.manifest().raw.clone();
    import(&mut app, &ctx, &root.join("shotlist-b3-r9.scenepkg"));
    assert_eq!(app.shotlist.status, "shotlist-refused");
    assert_eq!(
        app.shotlist.active().unwrap().guide.manifest().raw,
        previous
    );
    import(&mut app, &ctx, &root.join("shotlist-b3-r8.scenepkg"));
    let decision = decision(
        &app.shotlist,
        &app.shotlist.candidate.as_ref().unwrap().admitted.manifest,
    );
    let UpdateDecision::Update(delta) = decision else {
        panic!("expected update")
    };
    assert_eq!(delta.added, vec!["b3_s4"]);
    assert_eq!(delta.removed, vec!["b3_s3"]);
    confirm(&mut app, &ctx);
    wait(&mut app, &ctx);
    assert_eq!(
        app.shotlist.active().unwrap().guide.manifest().revision,
        "8"
    );
}

#[test]
fn actual_localized_analyze_confirm_navigate_close_controls_preserve_editor() {
    use egui::accesskit::Role;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("owned.scenepkg");
    write_package(&path, &source());
    for language in [
        ct_i18n::Language::English,
        ct_i18n::Language::German,
        ct_i18n::Language::Russian,
    ] {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1024.0, 900.0))
            .build_ui_state(
                move |ui, state: &mut Option<EditorApp>| {
                    let app = state.get_or_insert_with(|| {
                        let mut app = EditorApp::new_without_playback(
                            ui.ctx(),
                            Settings {
                                language: Some(language),
                                ..Default::default()
                            },
                            None,
                            None,
                        );
                        app.state.run(Action::ImportShotlist);
                        app
                    });
                    app.show(ui);
                },
                None,
            );
        h.run_steps(3);
        let snapshot = h.state().as_ref().unwrap().root_project().clone();
        select_path(h.state_mut().as_mut().unwrap(), path.clone());
        let click = |h: &mut Harness<'_, Option<EditorApp>>, id: &str| {
            h.run_steps(2);
            let label = ct_i18n::tr(id);
            let node = h.get_by_role_and_label(Role::Button, &label);
            assert!(!node.accesskit_node().is_disabled(), "{id}");
            node.click();
            h.run_steps(2);
        };
        click(&mut h, "shotlist-analyze");
        let deadline = Instant::now() + Duration::from_secs(12);
        while h.state().as_ref().unwrap().shotlist.is_busy() {
            h.run_steps(1);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        h.run_steps(3);
        assert!(
            h.state().as_ref().unwrap().shotlist.candidate.is_some(),
            "{:?}",
            h.state().as_ref().unwrap().shotlist.report
        );
        click(&mut h, "shotlist-confirm");
        while h.state().as_ref().unwrap().shotlist.is_busy() {
            h.run_steps(1);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        h.run_steps(3);
        assert_eq!(h.state().as_ref().unwrap().shotlist.guides.len(), 1);
        click(&mut h, "shotlist-guide-next");
        assert_eq!(
            h.state()
                .as_ref()
                .unwrap()
                .shotlist
                .active()
                .unwrap()
                .guide
                .selected_shot()
                .unwrap()
                .id,
            "second"
        );
        click(&mut h, "shotlist-guide-previous");
        assert_eq!(
            h.state()
                .as_ref()
                .unwrap()
                .shotlist
                .active()
                .unwrap()
                .guide
                .selected_shot()
                .unwrap()
                .id,
            "first"
        );
        click(&mut h, "batch-close");
        let app = h.state().as_ref().unwrap();
        assert!(!app.shotlist.open);
        assert_eq!(app.root_project(), &snapshot);
        assert!(!app.doc.editor.can_undo());
    }
}
