use super::*;

pub fn flow() {
    use ct_app::app::Pending;
    use ct_app::ui::{groups, project_package};
    use ct_model::{Annotation, Time};
    let fixture = generate_fixture(
        "package-source.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=160x90:r=10:d=2",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:sample_rate=48000:duration=2",
            "-c:v",
            "ffv1",
            "-c:a",
            "pcm_s16le",
            "-shortest",
        ],
    );
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("package-smoke-{stamp}"));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("original.mkv");
    std::fs::copy(fixture, &source).unwrap();
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![source.clone()]);
    run_until(&mut h, |a| {
        !a.media.is_busy() && !a.root_project().media.is_empty()
    });
    let media = app(&mut h).root_project().media[0].id;
    let child = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    let group = app(&mut h)
        .edit("Package group", |p| p.timeline.group_clips(&[child]))
        .unwrap();
    groups::open(app(&mut h), group);
    run_until(&mut h, |a| a.player.frame(child).is_some());
    let original = app(&mut h).player.frame(child).unwrap();
    let project = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let archive = root.join(format!("lesson.{}", ct_brand::PACKAGE_EXT));
    let ctx = h.ctx.clone();
    project_package::begin_pack(&ctx, app(&mut h), archive.clone());
    run_until(&mut h, |a| !a.state.project_package.is_busy());
    assert!(archive.is_file());
    assert_eq!(app(&mut h).root_project(), &project);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        history,
        "packing adds no history step"
    );
    // Release the old decoder before removing only this scenario's source copy.
    app(&mut h).perform(Pending::NewProject);
    // Filmstrip cancellation releases native file handles on its worker.
    run_until(&mut h, |a| !a.filmstrips.is_busy());
    h.run_idle();
    std::fs::remove_file(&source).unwrap();
    app(&mut h)
        .add_annotation(Annotation::text("Unsaved draft"), Some(0), Time::ZERO)
        .unwrap();
    let draft = app(&mut h).root_project().clone();
    let unpacked = root.join("unpacked");
    project_package::begin_unpack(&ctx, app(&mut h), archive, unpacked.clone());
    run_until(&mut h, |a| {
        !a.state.project_package.is_busy() && a.state.pending.is_some()
    });
    assert_eq!(
        app(&mut h).root_project(),
        &draft,
        "unpacking waits before replacing a dirty document"
    );
    h.get_by_label("Don’t Save").click();
    h.run_idle();
    assert!(
        app(&mut h)
            .doc
            .path
            .as_ref()
            .unwrap()
            .starts_with(unpacked.canonicalize().unwrap())
    );
    assert_eq!(app(&mut h).root_project().timeline, project.timeline);
    assert!(!app(&mut h).doc.is_dirty());
    assert!(app(&mut h).root_project().media[0].path.is_file());
    assert!(!source.exists());
    groups::open(app(&mut h), group);
    run_until(&mut h, |a| a.player.frame(child).is_some());
    let decoded = app(&mut h).player.frame(child).unwrap();
    assert_eq!(
        decoded.rgba, original.rgba,
        "the relocated native decoder reads identical pixels without the original file"
    );
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10b-package-{suffix}"));
    }
}
