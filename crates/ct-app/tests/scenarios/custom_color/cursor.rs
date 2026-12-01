//! Actual package review with an edited, trimmed/retimed recorded cursor signal.
use super::*;
use ct_media::{MediaWriter, RateControl, VideoSettings};
use ct_model::cursor::{CursorRecord, CursorWriter};
use ct_model::{FrameRate, Speed};

#[test]
fn custom_color_recorded_cursor_preview_apply_export_and_undo() {
    let _guard = crate::UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let owned = crate::failure_artifacts::FailureArtifacts::new("ct-custom-color-cursor-");
    let video = owned.path().join("generated.mkv");
    let sidecar = owned.path().join("generated.ctcursor");
    let package = owned.path().join("cursor.ctfx");
    let settings = VideoSettings {
        encoder: "ffv1".into(),
        width: 64,
        height: 36,
        frame_rate: FrameRate::new(10, 1),
        rate: RateControl::Quality(0),
        keyframe_interval: None,
        preset: None,
    };
    let mut writer = MediaWriter::create(&video, Some(&settings), None, &[]).unwrap();
    for _ in 0..30 {
        writer
            .write_video(&[230, 40, 60, 255].repeat(64 * 36), 64, 36)
            .unwrap();
    }
    writer.finish().unwrap();
    let mut writer = CursorWriter::new(std::fs::File::create(&sidecar).unwrap(), 64, 36).unwrap();
    for (ms, x, y) in [(0, 0.0, 0.0), (2000, 0.0, 0.0), (3000, 64.0, 36.0)] {
        writer
            .write(&CursorRecord::Move {
                t: Time::from_millis(ms),
                x,
                y,
                image: 0,
                visible: true,
            })
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    std::fs::write(&package,br#"{"version":1,"profile":"clip-color-cursor-v1","name":"Cursor signal","author":"Generated test fixture","license":"CC0-1.0","expression":"vec3f(cursor, cursor_available)","parameters":[],"required_capabilities":["recorded-cursor"]}"#).unwrap();
    let originals = [&video, &sidecar, &package].map(|p| std::fs::read(p).unwrap());
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    h.run_idle();
    app(&mut h).import_files(vec![video.clone()]);
    run_until(&mut h, |a| {
        !a.media.is_busy() && !a.project().media.is_empty()
    });
    let media = app(&mut h).project().media[0].id;
    let id = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    app(&mut h)
        .edit("Generated recorded cursor edits", |p| {
            p.settings.canvas = [64, 36];
            p.media.iter_mut().find(|m| m.id == media).unwrap().cursor = Some(sidecar.clone());
            let at = p.timeline.find(id).unwrap();
            let clip = &mut p.timeline.tracks[at.track].clips[at.index];
            clip.source_in = Time::from_millis(1000);
            clip.duration = Time::from_millis(1000);
            clip.speed = Speed::from_factor(2.0);
            clip.cursor.hidden = true;
            clip.cursor.smoothing = 0.0;
            clip.cursor
                .path
                .set_point(Time::from_millis(2000), Some([0.75, 0.25]))
                .unwrap();
            clip.transform.crop.value = [0.125, 0.0, 0.125, 0.0];
            Ok(())
        })
        .unwrap();
    let time = Time::from_millis(500);
    app(&mut h).set_selection(vec![id]);
    app(&mut h).state.playhead = time;
    run_until(&mut h, |a| {
        a.player.position() == time && a.player.frame(id).is_some() && a.player.frames_ready()
    });
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    click(&mut h, Role::Button, "custom-color-title");
    ct_app::custom_color::submit_package(app(&mut h), &package);
    h.run_idle();
    click(&mut h, Role::Button, "custom-color-preview");
    let rect = h
        .get_by_role_and_label(Role::Image, &ct_i18n::tr("custom-color-preview"))
        .rect();
    let pixels = h.render().unwrap();
    let center = rect.center();
    assert_eq!(
        pixels.get_pixel(center.x as u32, center.y as u32).0,
        [191, 64, 255, 255]
    );
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    click(&mut h, Role::Button, "prefs-apply");
    let applied = app(&mut h).root_project().clone();
    let mut expected = before.clone();
    let at = expected.timeline.find(id).unwrap();
    expected.timeline.tracks[at.track].clips[at.index]
        .effects
        .custom_color = applied
        .timeline
        .clip(id)
        .unwrap()
        .effects
        .custom_color
        .clone();
    assert_eq!(
        applied, expected,
        "Apply changes only the chosen effect slot"
    );
    let pixel = (18 * 64 + 32) * 4;
    let frame = ct_engine::export::render_frame(&applied, time, [64, 36], None).unwrap();
    assert_eq!(&frame[pixel..pixel + 4], &[191, 64, 255, 255]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &applied);
    let path = owned.path().join("cursor-effect.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    assert_eq!(ct_model::Project::load(&path).unwrap(), applied);
    let mut missing = applied.clone();
    missing
        .media
        .iter_mut()
        .find(|m| m.id == media)
        .unwrap()
        .cursor = None;
    let frame = ct_engine::export::render_frame(&missing, time, [64, 36], None).unwrap();
    assert_eq!(
        &frame[pixel..pixel + 4],
        &[0, 0, 0, 255],
        "missing data uses availability0, not live cursor"
    );
    for (path, original) in [&video, &sidecar, &package].into_iter().zip(originals) {
        assert_eq!(std::fs::read(path).unwrap(), original);
    }
    ct_i18n::set_language(Language::English);
}
