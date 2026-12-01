use super::*;
use ct_model::cursor::{CursorRecord, CursorWriter};
use ct_model::recording_drawing::{Drawing, DrawingEvent, DrawingTool, RecordedPoint};
use ct_model::{ClipSource, Time};

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).edit("Source-sized pen fixture", |p| {
        p.settings.canvas = [640, 360];
        Ok(())
    });
    let screen = generate_fixture(
        "freehand-pen-recording.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=black:s=640x360:r=10:d=4",
            "-c:v",
            "ffv1",
            "-metadata:s:v:0",
            &format!("title={}", ct_model::media::stream_title::SCREEN),
        ],
    );
    let sidecar = screen.with_extension(ct_brand::CURSOR_EXT);
    let mut writer = CursorWriter::new(std::fs::File::create(&sidecar).unwrap(), 640, 360).unwrap();
    let drawing = Drawing {
        tool: DrawingTool::Pen,
        from: [80.0, 80.0],
        to: [80.0, 80.0],
        color: [255, 0, 0, 255],
        width: 8.0,
        amount: 0.0,
        points: [
            [80.0, 80.0],
            [240.0, 80.0],
            [240.0, 180.0],
            [80.0, 180.0],
            [80.0, 80.0],
        ]
        .into_iter()
        .enumerate()
        .map(|(i, position)| RecordedPoint {
            position,
            elapsed: Time::from_seconds(i as f64 * 0.5),
        })
        .collect(),
    };
    writer
        .write(&CursorRecord::Drawing {
            t: Time::from_seconds(2.5),
            event: DrawingEvent::Add { id: 1, drawing },
        })
        .unwrap();
    writer
        .write(&CursorRecord::Drawing {
            t: Time::from_seconds(3.5),
            event: DrawingEvent::Clear,
        })
        .unwrap();
    writer.flush().unwrap();
    drop(writer);
    let original_log = std::fs::read(&sidecar).unwrap();
    let original_video = std::fs::read(&screen).unwrap();
    app(&mut h).import_recording_with_webcam(screen.clone(), sidecar.clone(), None);
    run_until(&mut h, |a| {
        a.state.quick_layout.is_some() && !a.media.is_busy()
    });
    h.run_steps(2);
    keep_recording_layout(&mut h);
    let group = app(&mut h).state.selection[0];
    h.get_by_label("Open group").click();
    h.run_idle();
    assert_eq!(app(&mut h).doc.editor.path(), [group]);
    let pen = app(&mut h)
        .project()
        .timeline
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .find(|c| matches!(&c.source, ClipSource::Annotation(a) if a.freehand.is_some()))
        .unwrap()
        .id;
    let annotation = |h: &mut Harness<'static, Option<EditorApp>>| {
        let ClipSource::Annotation(a) = &app(h).project().timeline.clip(pen).unwrap().source else {
            panic!()
        };
        a.as_ref().clone()
    };
    let geometry = annotation(&mut h).freehand.unwrap();
    assert_eq!(geometry.points.len(), 5);
    let frame = |h: &mut Harness<'static, Option<EditorApp>>, seconds| {
        ct_engine::export::render_frame(
            app(h).root_project(),
            Time::from_seconds(seconds),
            [640, 360],
            None,
        )
        .unwrap()
    };
    let red = |pixels: &[u8], x: usize, y: usize| {
        let i = (y * 640 + x) * 4;
        pixels[i] > 200 && pixels[i + 1] < 30 && pixels[i + 2] < 30
    };
    let partial = frame(&mut h, 1.25);
    assert!(red(&partial, 160, 80), "already drawn top edge is present");
    assert!(
        !red(&partial, 160, 180),
        "future bottom edge remains absent"
    );
    assert!(red(&frame(&mut h, 2.75), 160, 180));
    assert!(!red(&frame(&mut h, 3.75), 160, 80), "clear ends the stroke");
    app(&mut h).state.selection = vec![pen];
    app(&mut h).state.playhead = Time::from_seconds(2.75);
    h.run_idle();
    let (target_node, target_tree) = h
        .get_by_role_and_label(
            egui::accesskit::Role::SpinButton,
            &ct_i18n::tr("recorder-draw-width"),
        )
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(16.0)),
        },
    ));
    h.run_idle();
    assert_eq!(annotation(&mut h).style.stroke.unwrap().width, 16.0);
    assert_eq!(annotation(&mut h).freehand.as_ref(), Some(&geometry));
    assert!(!red(&partial, 160, 86));
    assert!(
        red(&frame(&mut h, 1.25), 160, 86),
        "width edit reaches compositor"
    );
    h.get_by_label(&ct_i18n::tr("sketch-animate")).click();
    h.run_idle();
    assert!(annotation(&mut h).sketch.is_none());
    assert_eq!(annotation(&mut h).freehand.as_ref(), Some(&geometry));
    assert!(
        red(&frame(&mut h, 1.25), 160, 180),
        "animation off keeps the full path"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(annotation(&mut h).sketch.is_some());
    assert!(!red(&frame(&mut h, 1.25), 160, 180));
    app(&mut h).state.selection = vec![pen];
    app(&mut h).state.run(Action::Delete);
    h.run_idle();
    assert!(!red(&frame(&mut h, 2.75), 160, 80));
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    app(&mut h).state.selection = vec![pen];
    app(&mut h).edit("Restyle recorded pen", |p| {
        let at = p.timeline.find(pen).unwrap();
        let clip = &mut p.timeline.tracks[at.track].clips[at.index];
        clip.transform.position.value[0] += 20.0;
        clip.duration = Time::from_seconds(2.8);
        let ClipSource::Annotation(a) = &mut clip.source else {
            panic!()
        };
        a.style.stroke.as_mut().unwrap().color = [0, 255, 0, 255];
        Ok(())
    });
    h.run_idle();
    assert_eq!(annotation(&mut h).freehand.as_ref(), Some(&geometry));
    let edited = frame(&mut h, 2.75);
    let i = (180 * 640 + 260) * 4;
    assert!(edited[i] < 30 && edited[i + 1] > 200);
    let path = sidecar.with_extension(ct_brand::PROJECT_EXT);
    app(&mut h).doc.save_as(&path).unwrap();
    let saved = ct_model::Project::load(&path).unwrap();
    assert_eq!(saved.required_version(), 16);
    assert_eq!(saved.timeline, app(&mut h).root_project().timeline);
    assert_eq!(std::fs::read(&sidecar).unwrap(), original_log);
    assert_eq!(std::fs::read(&screen).unwrap(), original_video);
    for (language, code) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase13-freehand-pen-editor-{code}"));
    }
}
