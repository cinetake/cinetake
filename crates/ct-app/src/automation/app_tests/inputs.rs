use super::*;

fn bmp(path: &std::path::Path) {
    let mut data = vec![0_u8; 70];
    data[..2].copy_from_slice(b"BM");
    for (offset, value) in [(2, 70_u32), (10, 54), (14, 40), (18, 2), (22, 2), (34, 16)] {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    data[26..28].copy_from_slice(&1_u16.to_le_bytes());
    data[28..30].copy_from_slice(&24_u16.to_le_bytes());
    data[54..].fill(100);
    std::fs::write(path, data).unwrap();
}
fn grants(f: &mut Fixture, sequence: u64) -> (Option<U64>, Option<U64>) {
    match f
        .rpc(request(sequence, None, Command::Grants {}))
        .result
        .unwrap()
    {
        Outcome::Grants { project, media, .. } => (project, media),
        other => panic!("{other:?}"),
    }
}
// Input resource pins deliberately last until process exit. Keep only these
// generated inputs in the retained owned fixture directory (never user files).
fn finish_inputs(mut f: Fixture) {
    assert!(f.retire());
    std::mem::forget(f.directory.take());
}

#[test]
fn granted_project_open_uses_approved_candidate_and_acknowledges_before_revoke() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.connect();
    let path = f.path("replacement.ctproj");
    let mut replacement = Project::default();
    replacement.settings.canvas = [640, 360];
    replacement.save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let old_owner = f.app.doc.editor.owner();
    let settings = f.app.settings.clone();
    crate::automation::choose_project(&mut f.app, path.clone());
    assert!(f.app.automation.view().pending_input.is_some());
    assert_eq!(grants(&mut f, 1).0, None);
    crate::automation::approve_input(&mut f.app);
    let grant = grants(&mut f, 2).0.unwrap();
    let doc = inspect(&mut f, 3).document;
    let reply = f.rpc(request(4, Some(doc), Command::ProjectOpen { grant }));
    assert_eq!(
        reply.result,
        Ok(Outcome::Opened {
            session_revoked: true
        })
    );
    assert_ne!(f.app.doc.editor.owner(), old_owner);
    assert_eq!(f.app.root_project(), &replacement);
    assert!(!f.app.doc.is_dirty());
    assert!(!f.app.doc.editor.can_undo());
    assert_eq!(f.app.settings, settings);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    // The project JSON pin is released after adoption, unlike resource pins.
    f.app.doc.save_as(&path).unwrap();
    assert!(!f.app.automation.view().enabled);
    f.close();
}

#[test]
fn input_approval_and_open_refuse_stale_or_dirty_without_discarding_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.connect();
    let path = f.path("replacement.ctproj");
    Project::default().save(&path).unwrap();
    crate::automation::choose_project(&mut f.app, path.clone());
    f.app
        .doc
        .editor
        .apply("human change", |p| -> Result<(), ()> {
            p.settings.canvas = [700, 400];
            Ok(())
        })
        .unwrap();
    crate::automation::approve_input(&mut f.app);
    assert!(f.app.automation.view().project_input.is_none());
    assert!(f.app.automation.view().error.is_some());
    crate::automation::choose_project(&mut f.app, path);
    crate::automation::approve_input(&mut f.app);
    let grant = grants(&mut f, 1).0.unwrap();
    let before = f.app.root_project().clone();
    let owner = f.app.doc.editor.owner();
    let undo = f.app.doc.editor.undo_id();
    let doc = inspect(&mut f, 2).document;
    assert_eq!(
        f.rpc(request(3, Some(doc), Command::ProjectOpen { grant }))
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    assert!(f.app.doc.editor.can_undo());
    assert!(f.app.automation.view().enabled);
    f.close();
}

#[test]
fn granted_import_real_probe_retry_history_save_reopen_and_no_implicit_sidecar() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.connect();
    let a = f.path("one.bmp");
    let b = f.path("two.bmp");
    bmp(&a);
    bmp(&b);
    std::fs::write(
        a.with_extension(ct_brand::CURSOR_EXT),
        b"unapproved sibling bytes",
    )
    .unwrap();
    let before = f.app.root_project().clone();
    crate::automation::choose_media(&mut f.app, vec![a.clone(), b.clone()]);
    crate::automation::approve_input(&mut f.app);
    let grant = grants(&mut f, 1).1.unwrap();
    let doc = inspect(&mut f, 2).document;
    let start = request(3, Some(doc), Command::MediaImport { grant });
    let started = f.rpc(start.clone());
    let job = match &started.result {
        Ok(Outcome::Import { job, .. }) => *job,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        f.rpc(start),
        started,
        "retry is the same job, never another import"
    );
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(began.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
    }
    let info = inspect(&mut f, 4);
    let result = f
        .rpc(request(5, Some(info.document), Command::JobStatus { job }))
        .result
        .unwrap();
    let Outcome::Import { state, items, .. } = result else {
        panic!()
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 2);
    let ids = items.iter().map(|i| i.media.unwrap().0).collect::<Vec<_>>();
    assert_ne!(ids[0], ids[1]);
    assert_eq!(f.app.root_project().media.len(), 2);
    assert!(
        f.app
            .root_project()
            .media
            .iter()
            .all(|i| i.cursor.is_none() && i.info.video[0].width == 2)
    );
    let saved = f.path("imported.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        Document::open(&saved).unwrap().root_project(),
        f.app.root_project()
    );
    let doc = inspect(&mut f, 6).document;
    let r = f.rpc(request(7, Some(doc), Command::Undo {}));
    assert_eq!(f.app.root_project().media.len(), 1);
    let r = f.rpc(request(8, Some(document(&r)), Command::Undo {}));
    assert_eq!(f.app.root_project(), &before);
    let r = f.rpc(request(9, Some(document(&r)), Command::Redo {}));
    f.rpc(request(10, Some(document(&r)), Command::Redo {}))
        .result
        .unwrap();
    assert_eq!(
        f.app
            .root_project()
            .media
            .iter()
            .map(|m| m.id.0)
            .collect::<Vec<_>>(),
        ids
    );
    assert_eq!(
        std::fs::read(a.with_extension(ct_brand::CURSOR_EXT)).unwrap(),
        b"unapproved sibling bytes"
    );
    finish_inputs(f);
}

#[test]
fn granted_import_refuses_a_file_the_ui_already_imported() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.connect();
    let source = f.path("ui-imported.bmp");
    bmp(&source);
    // A UI import stores the ordinary spelling which file dialogs return.
    let ui_path = crate::automation::input_grants::ordinary_spelling(
        &std::fs::canonicalize(&source).unwrap(),
    );
    assert!(!ui_path.to_string_lossy().starts_with(r"\\?\"));
    let info = ct_media::probe(&source).unwrap();
    f.app
        .doc
        .editor
        .apply("Import media", |project| -> Result<(), ()> {
            project.media.push(ct_model::MediaItem {
                id: ct_model::MediaId(77),
                path: ui_path.clone(),
                name: "ui-imported.bmp".into(),
                info,
                cursor: None,
                provenance: None,
            });
            Ok(())
        })
        .unwrap();
    let before = f.app.root_project().clone();
    let undo = f.app.doc.editor.undo_id();
    crate::automation::choose_media(&mut f.app, vec![source.clone()]);
    crate::automation::approve_input(&mut f.app);
    let grant = grants(&mut f, 1).1.unwrap();
    let doc = inspect(&mut f, 2).document;
    let job = match f
        .rpc(request(3, Some(doc), Command::MediaImport { grant }))
        .result
    {
        Ok(Outcome::Import { job, .. }) => job,
        other => panic!("{other:?}"),
    };
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(began.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
    }
    let info = inspect(&mut f, 4);
    let Outcome::Import { state, items, .. } = f
        .rpc(request(5, Some(info.document), Command::JobStatus { job }))
        .result
        .unwrap()
    else {
        panic!("unexpected import result")
    };
    assert_eq!(state, "completed_with_errors");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].media, None);
    assert_eq!(
        items[0].error.as_deref(),
        Some("file is already in this project")
    );
    assert_eq!(f.app.root_project(), &before, "no second MediaItem");
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    finish_inputs(f);
}

#[test]
fn held_granted_import_cancel_and_new_owner_never_publish_late_media() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for replace_owner in [false, true] {
        let mut f = Fixture::new();
        f.connect();
        let a = f.path("held.bmp");
        bmp(&a);
        crate::automation::choose_media(&mut f.app, vec![a]);
        crate::automation::approve_input(&mut f.app);
        let hold = Arc::new(AtomicBool::new(false));
        f.app.automation.session.as_mut().unwrap().inputs.hold = Some(Arc::clone(&hold));
        let grant = grants(&mut f, 1).1.unwrap();
        let doc = inspect(&mut f, 2).document;
        let before = f.app.root_project().clone();
        let undo = f.app.doc.editor.undo_id();
        let start = f.rpc(request(
            3,
            Some(doc.clone()),
            Command::MediaImport { grant },
        ));
        let job = match start.result.unwrap() {
            Outcome::Import { job, .. } => job,
            other => panic!("{other:?}"),
        };
        assert!(f.app.automation.is_busy());
        if replace_owner {
            f.app.doc.editor = f.app.doc.editor.clone();
        } else {
            let response = f.rpc(request(4, Some(doc), Command::JobCancel { job }));
            assert!(matches!(response.result,Ok(Outcome::Import{state,..}) if state=="cancelling"));
        }
        let began = Instant::now();
        while f.app.automation.is_busy() {
            crate::automation::tick(&mut f.app, &f.ctx);
            assert!(began.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(f.app.root_project(), &before);
        assert_eq!(f.app.doc.editor.undo_id(), undo);
        assert!(f.app.root_project().media.is_empty());
        assert!(
            !hold.load(Ordering::Acquire),
            "cancel retired the held worker without releasing its test gate"
        );
        if replace_owner {
            assert!(!f.app.automation.view().enabled);
        }
        finish_inputs(f);
    }
}

mod sidecar;

#[test]
fn granted_open_refuses_pending_generated_recording_and_narration() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for narration in [false, true] {
        let mut f = Fixture::new();
        f.connect();
        let project_path = f.path("replacement.ctproj");
        Project::default().save(&project_path).unwrap();
        crate::automation::choose_project(&mut f.app, project_path.clone());
        crate::automation::approve_input(&mut f.app);
        let grant = grants(&mut f, 1).0.unwrap();
        let doc = inspect(&mut f, 2).document;
        let source = f.path("generated-pending.wav");
        let data = 3200_u32;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        for value in [16_u32, 0x0001_0001, 16000, 32000, 0x0010_0002] {
            wav.extend_from_slice(&value.to_le_bytes());
        }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data.to_le_bytes());
        wav.resize(44 + data as usize, 0);
        std::fs::write(&source, &wav).unwrap();
        if narration {
            crate::ui::narration::import(&mut f.app, source.clone(), Time::ZERO);
            assert!(f.app.is_placing_narration());
        } else {
            f.app
                .import_recording(source.clone(), f.path("unused.cursor"));
            assert!(f.app.is_placing_recording());
        }
        // Only automation is pumped: pending placement must itself gate Open,
        // without relying on a dirty document, modal UI or a live edit.
        assert!(!f.app.doc.is_dirty());
        assert!(!f.app.has_open_live_edit());
        let before = f.app.root_project().clone();
        let owner = f.app.doc.editor.owner();
        let settings = f.app.settings.clone();
        let undo = f.app.doc.editor.undo_id();
        let reply = f.rpc(request(3, Some(doc), Command::ProjectOpen { grant }));
        assert_eq!(reply.result.unwrap_err().code, Code::Busy);
        assert_eq!(f.app.doc.editor.owner(), owner);
        assert_eq!(f.app.root_project(), &before);
        assert_eq!(f.app.doc.editor.undo_id(), undo);
        assert_eq!(f.app.settings, settings);
        assert!(!f.app.doc.is_dirty());
        assert!(
            f.app
                .media
                .entries()
                .iter()
                .any(|entry| entry.path == source)
        );
        assert_eq!(std::fs::read(&source).unwrap(), wav);
        assert!(f.app.automation.view().enabled);

        // The Busy assertion above deliberately leaves the probe running. Drain
        // its generated waveform before the fixture removes the WAV on Windows.
        let deadline = Instant::now() + Duration::from_secs(10);
        while !f
            .app
            .media
            .entries()
            .iter()
            .any(|entry| entry.path == source && entry.waveform.is_some())
        {
            f.app.media.poll(&f.ctx);
            assert!(
                Instant::now() < deadline,
                "generated audio probe must finish"
            );
            thread::sleep(Duration::from_millis(2));
        }
        f.close();
    }
}
