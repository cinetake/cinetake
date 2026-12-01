//! Original B4 scripted session through actual B3/B4 controls and managed takes.
//! Picker results/checkbox consent are explicit fixture inputs; no device opens.
use super::*;

fn call(h: &mut H, action: panel::Action) {
    let ctx = a(h).takes.context.clone().unwrap();
    actions::execute(am(h), &ctx, action);
    h.run_steps(3);
}
fn guide(h: &mut H, path: PathBuf) {
    call(h, panel::Action::CloseWindow);
    am(h).state.run(crate::actions::Action::ImportShotlist);
    h.run_steps(3);
    crate::scene_package::shotlist::choose_package_for_test(am(h), path);
    click(h, "shotlist-analyze");
    until(h, |h| !a(h).shotlist.is_busy());
    click(h, "shotlist-confirm");
    until(h, |h| !a(h).shotlist.is_busy());
    assert!(crate::scene_package::shotlist::selected_snapshot(a(h)).is_some());
    click(h, "batch-close");
    am(h).state.run(crate::actions::Action::GuidedTakes);
    h.run_steps(3);
    assert!(a(h).takes.open);
}
fn at_a() -> String {
    "2026-11-06T09:01:10+01:00".into()
}
fn at_b() -> String {
    "2026-11-06T09:03:42+01:00".into()
}
fn at_c() -> String {
    "2026-11-06T09:06:05+01:00".into()
}
fn at_x() -> String {
    "2026-11-06T09:10:00+01:00".into()
}
fn at_d() -> String {
    "2026-11-06T10:15:30+01:00".into()
}
fn record(h: &mut H, shot: &str, clock: fn() -> String) -> String {
    call(h, panel::Action::SelectShot(shot.into()));
    am(h).takes.clock = clock;
    click(h, "take-session-new-workspace");
    let id = a(h).takes.selected_take.clone().unwrap();
    inject(h);
    click(h, "take-session-record-setup");
    h.run_steps(3);
    let start = format!(
        "{}  {}",
        egui_phosphor::regular::RECORD,
        ct_i18n::tr("recorder-start")
    );
    h.get_by_role_and_label(Role::Button, &start).click();
    h.run_steps(2);
    until(h, |h| {
        a(h).takes
            .native
            .as_ref()
            .is_some_and(|n| n.state() == crate::automation::protocol::RecordingState::Recording)
    });
    std::thread::sleep(Duration::from_millis(420));
    click(h, "recorder-stop");
    until(h, |h| {
        a(h).takes
            .state()
            .is_some_and(|s| s.takes.iter().any(|t| t.id == id && t.completed))
            && !a(h).takes.is_busy()
    });
    if a(h).state.quick_layout.is_some() {
        click(h, "quick-layout-skip");
    }
    assert!(!a(h).doc.is_dirty());
    assert_eq!(
        a(h).takes
            .state()
            .unwrap()
            .takes
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .recorded_at
            .as_deref(),
        Some(clock().as_str())
    );
    id
}
fn prefer(h: &mut H, id: &str) {
    call(h, panel::Action::SelectTake(id.into()));
    let label = ct_i18n::tr("take-session-preferred");
    let node = h.get_by_role_and_label(Role::CheckBox, &label);
    assert!(!node.accesskit_node().is_disabled());
    node.click();
    h.run_steps(3);
    assert!(
        a(h).takes
            .state()
            .unwrap()
            .takes
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .preferred
    );
}
fn discard(h: &mut H, id: &str) {
    call(h, panel::Action::SelectTake(id.into()));
    click(h, "take-session-discard");
    assert!(
        !a(h)
            .takes
            .state()
            .unwrap()
            .takes
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .kept
    );
}
fn take(h: &H, id: &str) -> session::TakeRecord {
    a(h).takes
        .state()
        .unwrap()
        .takes
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .clone()
}
fn outgoing(h: &mut H, path: PathBuf, check: impl FnOnce(&jobs::Batch)) {
    am(h).takes.form.destination = Some(path.clone());
    click(h, "take-session-prepare");
    until(h, |h| !a(h).takes.is_busy());
    let batch = a(h)
        .takes
        .ready
        .as_ref()
        .unwrap_or_else(|| panic!("{:?}", a(h).takes.status));
    assert_eq!(batch.rows.len(), 3);
    check(batch);
    // Actual outgoing review is painted; acknowledgement is programmatic.
    am(h).takes.form.reviewed = true;
    click(h, "take-session-confirm");
    until(h, |h| !a(h).takes.is_busy());
    assert!(path.is_file(), "{:?}", a(h).takes.status);
    assert!(a(h).takes.state().unwrap().pending.is_none());
}
#[test]
#[ignore = "explicit original B4 generated session, real controls/codec; set CT_B4_ACCEPTANCE_INPUT"]
fn original_two_exports_retain_ids_numbers_old_bytes_and_confirmed_guide_revisions() {
    let inputs = PathBuf::from(
        std::env::var_os("CT_B4_ACCEPTANCE_INPUT").expect("explicit frozen B4 input directory"),
    );
    let root = tempfile::Builder::new()
        .prefix("ct-b4-original-")
        .tempdir()
        .unwrap()
        .keep();
    eprintln!("CT_B4_ORIGINAL_ROOT={}", root.display());
    let selected_folder = root.join("session");
    fs::create_dir(&selected_folder).unwrap();
    let owned_root = root.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 1100.0))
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
                    app.recording_recovery = Some(crate::recording_recovery::State::new(
                        Registry::new(owned_root.join("registry")),
                    ));
                    app.recording_checkpoint_dir = Some(owned_root.join("recovery"));
                    app
                });
                app.show(ui);
            },
            None,
        );
    h.run_steps(3);
    let settings = a(&h).settings.clone();
    guide(&mut h, inputs.join("shotlist-b4-r1.scenepkg"));
    am(&mut h).takes.folder_fixture = Some(selected_folder.clone());
    click(&mut h, "take-session-create");
    until(&mut h, |h| !a(h).takes.is_busy());
    assert_eq!(a(&h).takes.state().unwrap().plan.revision, "40");
    let a_id = record(&mut h, "b4_shot_1", at_a);
    let b_id = record(&mut h, "b4_shot_1", at_b);
    prefer(&mut h, &b_id);
    let c_id = record(&mut h, "b4_shot_2", at_c);
    outgoing(&mut h, root.join("export-1.scenepkg"), |_| {});
    let original_a = take(&h, &a_id);
    let original_b = take(&h, &b_id);
    let c_project = a(&h)
        .takes
        .session
        .as_ref()
        .unwrap()
        .paths(&c_id)
        .unwrap()
        .project;
    let c_bytes = fs::read(&c_project).unwrap();
    call(&mut h, panel::Action::OpenTake { id: a_id.clone() });
    assert_eq!(a(&h).takes.workspace.as_ref().unwrap().take_id, a_id);
    am(&mut h)
        .doc
        .editor
        .apply_root_edit("Scripted ordinary take trim", |p| {
            for track in &mut p.timeline.tracks {
                for clip in &mut track.clips {
                    clip.duration = Time::from_millis(800);
                }
            }
            Ok(())
        })
        .unwrap();
    am(&mut h).state.run(crate::actions::Action::SaveProject);
    h.run_steps(4);
    assert!(!a(&h).doc.is_dirty());
    let x_id = record(&mut h, "b4_shot_1", at_x);
    discard(&mut h, &x_id);
    discard(&mut h, &c_id);
    guide(&mut h, inputs.join("shotlist-b4-r2.scenepkg"));
    click(&mut h, "take-session-update-guide");
    assert_eq!(a(&h).takes.state().unwrap().plan.revision, "41");
    let d_id = record(&mut h, "b4_shot_1", at_d);
    prefer(&mut h, &d_id);
    outgoing(&mut h, root.join("export-2.scenepkg"), |batch| {
        assert!(
            batch
                .rows
                .iter()
                .find(|r| r.take_id == b_id)
                .unwrap()
                .evaluated
                .reused,
            "unchanged B uses retained bytes before encoding"
        );
    });
    assert_eq!(
        (
            take(&h, &a_id).number,
            take(&h, &b_id).number,
            take(&h, &x_id).number,
            take(&h, &d_id).number
        ),
        (1, 2, 3, 4)
    );
    assert_eq!(take(&h, &a_id).shot_revision, "s1-a");
    assert_eq!(take(&h, &d_id).shot_revision, "s1-b");
    assert_eq!(take(&h, &a_id).versions.len(), 2);
    assert_ne!(
        take(&h, &a_id).versions[1].content.sha256,
        original_a.versions[0].content.sha256
    );
    assert_eq!(take(&h, &b_id).versions, original_b.versions);
    assert!(!take(&h, &b_id).preferred && take(&h, &d_id).preferred);
    assert!(!take(&h, &c_id).kept && !take(&h, &x_id).kept);
    assert!(take(&h, &x_id).versions.is_empty());
    assert_eq!(fs::read(&c_project).unwrap(), c_bytes);
    assert_eq!(a(&h).settings, settings);
    // Separate generated format extension; the two original exports above stay
    // exactly within the frozen B4 oracle. Do not rewrite old take bindings.
    let mut input =
        zip::ZipArchive::new(fs::File::open(inputs.join("shotlist-b4-r2.scenepkg")).unwrap())
            .unwrap();
    let mut raw: serde_json::Value =
        serde_json::from_reader(input.by_name("manifest.json").unwrap()).unwrap();
    assert!(raw["files"].as_array().unwrap().is_empty());
    raw["id"] = serde_json::json!("pkg_b4_portrait_r3");
    raw["origin"]["revision"] = serde_json::json!("42");
    raw["canvas"] = serde_json::json!({"width":90,"height":160,"frameRate":{"num":24,"den":1},"sampleRate":44100});
    let portrait = root.join("portrait-guide.scenepkg");
    let mut writer = zip::ZipWriter::new(fs::File::create(&portrait).unwrap());
    writer
        .start_file("manifest.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut writer, &serde_json::to_vec(&raw).unwrap()).unwrap();
    writer.finish().unwrap();
    guide(&mut h, portrait);
    click(&mut h, "take-session-update-guide");
    let before = a(&h).root_project().clone();
    let d_first = take(&h, &d_id).versions[0].clone();
    assert_eq!(before.settings.canvas, [160, 90]);
    click(&mut h, "take-session-rerender");
    let mut expected = before.clone();
    expected.settings.canvas = [90, 160];
    expected.settings.frame_rate = ct_model::FrameRate::new(24, 1);
    expected.settings.sample_rate = 44100;
    assert_eq!(a(&h).root_project(), &expected);
    outgoing(&mut h, root.join("export-3-portrait.scenepkg"), |batch| {
        for row in &batch.rows {
            if row.take_id == d_id {
                assert!(!row.evaluated.reused);
                assert_eq!(row.evaluated.presentation.video.size, [90, 160]);
                assert_eq!(row.evaluated.presentation.video.frames, 24);
                assert_eq!(row.evaluated.presentation.audio.sample_rate, 44100);
            } else {
                assert!(row.evaluated.reused, "old A/B keep their recorded format");
                assert_eq!(row.evaluated.presentation.video.size, [160, 90]);
                assert_eq!(row.evaluated.presentation.audio.sample_rate, 48000);
            }
        }
    });
    assert_eq!(take(&h, &d_id).versions.len(), 2);
    assert_eq!(take(&h, &d_id).versions[0], d_first);
    assert_eq!(take(&h, &d_id).versions[1].content.canvas.width, 90);
    assert_eq!(take(&h, &d_id).versions[1].content.canvas.height, 160);
    assert_eq!(
        take(&h, &d_id).canvas.width,
        160,
        "captured canvas stays immutable"
    );
    am(&mut h).state.run(crate::actions::Action::Undo);
    h.run_steps(4);
    assert_eq!(
        a(&h).root_project(),
        &before,
        "one Undo restores all authored format fields"
    );
    outgoing(&mut h, root.join("export-4-undo.scenepkg"), |batch| {
        let item = batch
            .plan
            .items
            .iter()
            .find(|i| i.input.take_id == d_id)
            .unwrap();
        assert_eq!(item.version, 1);
        assert_eq!(item.input.content, d_first.content);
        assert!(batch.rows.iter().all(|row| row.evaluated.reused));
    });
    assert_eq!(
        take(&h, &d_id).versions.len(),
        2,
        "Undo does not erase published history"
    );
    assert_eq!(a(&h).settings, settings);
    let final_state = a(&h).takes.state().unwrap().clone();
    assert_eq!(final_state.takes.len(), 5);
    assert!(final_state.takes.iter().all(|t| t.shot_id != "b4_shot_3"));
    drop(h);
    let reopened = session::Session::open(&selected_folder, &AtomicBool::new(false)).unwrap();
    assert_eq!(reopened.snapshot(), &final_state);
    fs::write(
        root.join("session-final.json"),
        serde_json::to_vec_pretty(&final_state).unwrap(),
    )
    .unwrap();
}
