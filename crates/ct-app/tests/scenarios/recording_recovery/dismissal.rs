//! Dismissing owned broken offers through the rendered modal preserves originals.
use super::*;

pub(super) fn scenario(language: Language, suffix: &str) {
    let directory = tempfile::tempdir().unwrap();
    let registry = Registry::new(directory.path().join("registry"));
    let mut originals = Vec::new();
    for name in ["First.mkv", "Second.mkv", "Third.mkv"] {
        let session = registry.begin(&directory.path().join(name)).unwrap();
        let paths = session.paths().clone();
        let descriptor = registry.root().join(session.id()).join("session.json");
        drop(session);
        for (path, content) in [
            (paths.media, b"owned original media".as_slice()),
            (paths.cursor, b"owned original cursor".as_slice()),
            (descriptor, b"owned broken descriptor".as_slice()),
        ] {
            std::fs::write(&path, content).unwrap();
            originals.push((path, content.to_vec()));
        }
    }

    let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
    h.run_idle();
    let blank = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let dirty = app(&mut h).doc.is_dirty();
    let ctx = h.ctx.clone();
    app(&mut h).recording_recovery = Some(ct_app::recording_recovery::State::new(registry.clone()));
    app(&mut h).discover_recordings(&ctx);
    run_until(&mut h, |app| {
        app.recording_recovery
            .as_ref()
            .is_some_and(|state| state.is_open() && !state.is_busy())
    });
    h.run_idle();
    let dismiss = ct_i18n::tr("recording-recovery-dismiss");
    assert_eq!(h.get_all_by_label(&dismiss).count(), 3);
    screenshot(&mut h, &format!("phase13-recovery-dismiss-{suffix}"));
    h.get_all_by_label(&dismiss).next().unwrap().click();
    h.run_steps(2);
    run_until(&mut h, |app| {
        app.recording_recovery
            .as_ref()
            .is_some_and(|state| !state.is_busy())
    });
    h.run_idle();
    assert_eq!(h.get_all_by_label(&dismiss).count(), 2);
    assert_eq!(registry.discover().unwrap().len(), 2);
    h.get_by_label(&ct_i18n::tr("recording-recovery-dismiss-all"))
        .click();
    h.run_steps(2);
    run_until(&mut h, |app| !app.recording_recovery_open());
    assert!(registry.discover().unwrap().is_empty());
    assert_eq!(app(&mut h).root_project(), &blank);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(app(&mut h).doc.is_dirty(), dirty);
    for (path, bytes) in originals {
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }

    // A new state and registry instance stand in for the next application start.
    app(&mut h).recording_recovery = Some(ct_app::recording_recovery::State::new(Registry::new(
        registry.root().to_owned(),
    )));
    app(&mut h).discover_recordings(&ctx);
    run_until(&mut h, |app| {
        app.recording_recovery
            .as_ref()
            .is_some_and(|state| !state.is_busy())
    });
    h.run_idle();
    assert!(!app(&mut h).recording_recovery_open());
    drop(h);
    directory.close().unwrap();
}
