use super::*;
use ct_model::annotation::{AnnotationKind, EffectKind};
use ct_model::cursor::{CursorRecord, CursorWriter};
use ct_model::recording_drawing::{Drawing, DrawingEvent, DrawingTool};
use ct_model::{ClipSource, Time};

pub fn flow() {
    #[cfg(windows)]
    controls();
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).edit("Source-sized fixture", |p| {
        p.settings.canvas = [640, 360];
        Ok(())
    });
    let screen = generate_fixture(
        "editable-drawing-recording.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=10:d=3",
            "-c:v",
            "ffv1",
            "-metadata:s:v:0",
            &format!("title={}", ct_model::media::stream_title::SCREEN),
        ],
    );
    let sidecar = screen.with_extension(ct_brand::CURSOR_EXT);
    let mut writer = CursorWriter::new(std::fs::File::create(&sidecar).unwrap(), 640, 360).unwrap();
    for (index, (tool, from, to)) in [
        (DrawingTool::Arrow, [35.0, 45.0], [180.0, 85.0]),
        (DrawingTool::Pixelate, [190.0, 100.0], [430.0, 250.0]),
        (DrawingTool::Highlight, [460.0, 80.0], [600.0, 140.0]),
        (DrawingTool::Rectangle, [70.0, 220.0], [160.0, 300.0]),
    ]
    .into_iter()
    .enumerate()
    {
        writer
            .write(&CursorRecord::Drawing {
                t: Time::from_seconds(0.5),
                event: DrawingEvent::Add {
                    id: index as u64 + 1,
                    drawing: Drawing {
                        points: Vec::new(),
                        tool,
                        from,
                        to,
                        color: [255, 220, 40, 255],
                        width: 5.0,
                        amount: if tool == DrawingTool::Pixelate {
                            32.0
                        } else {
                            0.55
                        },
                    },
                },
            })
            .unwrap();
    }
    writer
        .write(&CursorRecord::Drawing {
            t: Time::from_seconds(2.5),
            event: DrawingEvent::Clear,
        })
        .unwrap();
    writer.flush().unwrap();
    drop(writer);
    let original = std::fs::read(&sidecar).unwrap();
    app(&mut h).import_recording_with_webcam(screen.clone(), sidecar.clone(), None);
    run_until(&mut h, |app| {
        app.state.quick_layout.is_some() && !app.media.is_busy()
    });
    h.run_steps(2);
    keep_recording_layout(&mut h);
    let group = app(&mut h).state.selection[0];
    let placed = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(app(&mut h).root_project().timeline.clip(group).is_none());
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &placed);
    app(&mut h).state.selection = vec![group];
    h.run_idle();
    h.get_by_label("Open group").click();
    h.run_idle();
    assert_eq!(app(&mut h).doc.editor.path(), [group]);
    let timeline = &app(&mut h).project().timeline;
    assert_eq!(
        timeline.all_clip_ids().len(),
        5,
        "source and four editable objects"
    );
    let mask = timeline.tracks.iter().flat_map(|t| &t.clips).find(|c| matches!(&c.source,
        ClipSource::Annotation(a) if matches!(&a.kind, AnnotationKind::Effect(e) if e.kind == EffectKind::Pixelate))).unwrap().id;
    app(&mut h).state.selection = vec![mask];
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    h.run_idle();
    let masked = ct_engine::export::render_frame(
        app(&mut h).root_project(),
        Time::from_seconds(1.0),
        [640, 360],
        None,
    )
    .unwrap();
    app(&mut h).state.run(Action::Delete);
    h.run_idle();
    assert!(app(&mut h).project().timeline.clip(mask).is_none());
    let bare = ct_engine::export::render_frame(
        app(&mut h).root_project(),
        Time::from_seconds(1.0),
        [640, 360],
        None,
    )
    .unwrap();
    let mut changed = 0;
    for y in 0..360 {
        for x in 0..640 {
            let i = (y * 640 + x) * 4;
            if masked[i..i + 4] != bare[i..i + 4] {
                assert!(
                    (188..432).contains(&x) && (98..252).contains(&y),
                    "mask changed outside source coordinates at {x},{y}"
                );
                changed += 1;
            }
        }
    }
    assert!(
        changed > 1500,
        "deleting the editable mask reveals underlying original pixels: {changed}"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    app(&mut h).state.selection = vec![mask];
    h.run_idle();
    // The standard property inspector edits the imported effect; no recorder-specific editor.
    let (target_node, target_tree) = h
        .get_by_role_and_label(egui::accesskit::Role::Slider, "Block size")
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(48.0)),
        },
    ));
    h.run_idle();
    let ClipSource::Annotation(a) = &app(&mut h).project().timeline.clip(mask).unwrap().source
    else {
        panic!()
    };
    assert!(matches!(&a.kind, AnnotationKind::Effect(e) if (e.amount - 48.0).abs() < 0.01));
    app(&mut h).edit("Adjust recorded drawing", |p| {
        let at = p.timeline.find(mask).unwrap();
        let clip = &mut p.timeline.tracks[at.track].clips[at.index];
        clip.transform.position.value[0] += 20.0;
        clip.duration = Time::from_seconds(1.0);
        Ok(())
    });
    h.run_idle();
    let path = sidecar.with_extension(ct_brand::PROJECT_EXT);
    app(&mut h).doc.save_as(&path).unwrap();
    let saved = ct_model::Project::load(&path).unwrap();
    assert_eq!(saved.timeline, app(&mut h).root_project().timeline);
    assert_eq!(
        std::fs::read(&sidecar).unwrap(),
        original,
        "editing leaves the recording log unchanged"
    );
    for (language, code) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase13-live-drawings-editor-{code}"));
    }
    // Missing log data may contain masks. Neither automatic nor manual placement
    // may quietly insert the uncovered original and claim a successful handoff.
    let mut failed = harness(Language::English, ThemeChoice::Dark);
    failed.run_idle();
    let missing = sidecar.with_extension("missing-drawing-log");
    assert!(!missing.exists());
    app(&mut failed).import_recording_with_webcam(screen, missing, None);
    run_until(&mut failed, |app| {
        !app.media.entries().is_empty() && !app.media.is_busy()
    });
    failed.run_idle();
    assert!(
        app(&mut failed)
            .root_project()
            .timeline
            .all_clip_ids()
            .is_empty()
    );
    let id = app(&mut failed).media.entries()[0].id;
    assert!(
        app(&mut failed)
            .add_media_to_timeline(id, 0, Time::ZERO)
            .is_none()
    );
}

#[cfg(windows)]
fn controls() {
    use ct_app::ui::recorder::DrawingControls;
    for (language, code) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        ct_i18n::set_language(language);
        let render_state = egui_kittest::wgpu::create_render_state(
            egui_kittest::wgpu::default_wgpu_setup(),
            Default::default(),
        );
        let mut controls = DrawingControls::default();
        controls.toggle();
        let mut h = Harness::builder()
            .with_size(egui::vec2(520.0, 260.0))
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                render_state,
            ))
            .build_ui_state(
                |ui, state: &mut DrawingControls| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        ui.label("00:12");
                        state.show(ui, false);
                    });
                },
                controls,
            );
        ct_app::theme::apply(&h.ctx, ThemeChoice::Dark);
        h.run_steps(3);
        for key in [
            "recorder-draw-pointer",
            "recorder-draw-pen",
            "annotation-arrow",
            "shape-rectangle",
            "effect-highlight",
            "effect-pixelate",
            "recorder-draw-undo",
            "recorder-draw-clear",
            "recorder-draw-hint",
        ] {
            let label = ct_i18n::tr(key);
            let node = h.get_by_label(&label);
            assert!(
                h.ctx.content_rect().contains_rect(node.rect()),
                "{code}: clipped {label}"
            );
        }
        h.get_by_label(&ct_i18n::tr("effect-pixelate")).click();
        h.run_steps(2);
        h.get_by_label(&ct_i18n::tr("recorder-draw-pointer"))
            .click();
        h.run_steps(2);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-screens");
        std::fs::create_dir_all(&dir).unwrap();
        h.render()
            .unwrap()
            .save(dir.join(format!("phase13-live-drawings-controls-{code}.png")))
            .unwrap();
    }
    ct_i18n::set_language(Language::English);
}
