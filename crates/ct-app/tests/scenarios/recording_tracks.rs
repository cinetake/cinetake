//! SPEC R11: a finished recording opens in the editor with every source as its own clip
//! on its own track (screen picture, microphone, system audio, webcam), in sync through
//! the recording's source clock, with one undo step and the quick layout preserved.
use super::*;
use ct_model::{ClipId, ClipSource, MediaId, Project, Speed, Time};

pub fn flow() {
    use ct_app::ui::quick_layout;
    use ct_model::cursor::{CursorRecord, CursorWriter};
    use ct_model::media::stream_title;

    // As the recorder writes them: the screen file holds the picture, the microphone and
    // the system audio (different pitches and levels); the webcam file only a picture.
    let screen_path = generate_fixture(
        "recording-four-roles.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=10:d=4",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=4,volume=4",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=880:sample_rate=48000:duration=4,volume=0.8",
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-map",
            "2:a",
            "-c:v",
            "ffv1",
            "-c:a",
            "pcm_s16le",
            "-metadata:s:v:0",
            &format!("title={}", stream_title::SCREEN),
            "-metadata:s:a:0",
            &format!("title={}", stream_title::MICROPHONE),
            "-metadata:s:a:1",
            &format!("title={}", stream_title::SYSTEM_AUDIO),
        ],
    );
    let camera_path = generate_fixture(
        "recording-four-roles-camera.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=blue:s=320x180:r=10:d=4",
            "-c:v",
            "ffv1",
            "-metadata:s:v:0",
            &format!("title={}", stream_title::WEBCAM),
        ],
    );
    let sidecar = screen_path.with_extension(ct_brand::CURSOR_EXT);
    let mut writer = CursorWriter::new(std::fs::File::create(&sidecar).unwrap(), 640, 360).unwrap();
    for (at, label) in [(1.2, "Screen chapter α"), (2.8, "Screen chapter Б")] {
        writer
            .write(&CursorRecord::Marker {
                t: Time::from_seconds(at),
                label: label.into(),
            })
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    let original_log = std::fs::read(&sidecar).unwrap();

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    import(&mut h, &screen_path, &sidecar, &camera_path);
    let (screen_media, camera_media) = media_ids(&mut h, &screen_path, &camera_path);
    let placed = app(&mut h).root_project().clone();
    let roles = recording_roles(&placed, screen_media, camera_media);
    let selected = app(&mut h).state.selection.clone();
    assert_eq!(
        selected.len(),
        4,
        "screen, microphone, system audio and camera are separate clips"
    );
    assert!(roles.iter().all(|id| selected.contains(id)));
    assert_in_sync(&placed, &roles);
    assert_eq!(app(&mut h).state.playhead, Time::ZERO);
    let tracks: Vec<_> = roles
        .iter()
        .map(|id| placed.timeline.find(*id).unwrap().track)
        .collect();
    assert_eq!(tracks, [0, 1, 2, 3], "one track each, the webcam on top");
    assert_eq!(placed.timeline.clip(roles[0]).unwrap().markers.len(), 2);
    assert!(
        roles[1..]
            .iter()
            .all(|id| placed.timeline.clip(*id).unwrap().markers.is_empty())
    );
    assert_eq!(
        placed.timeline.resolved_markers().len(),
        2,
        "chapter points are not duplicated on audio or camera"
    );
    keep_recording_layout(&mut h);
    assert_eq!(
        app(&mut h).root_project(),
        &placed,
        "keeping the layout has no edit"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(
        app(&mut h)
            .root_project()
            .timeline
            .all_clip_ids()
            .is_empty(),
        "one undo removes all four placed parts"
    );
    assert_eq!(
        app(&mut h).root_project().media.len(),
        2,
        "placement undo retains the imported files"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &placed);

    // The quick layout restyles the two pictures only.
    quick_layout::open(app(&mut h), roles[0], Some(roles[3]));
    h.run_steps(2);
    h.run_idle();
    h.get_by_label("Portrait 9:16").click();
    h.run_idle();
    h.get_by_label("Soft frame").click();
    h.run_idle();
    h.get_by_label("Circle").click();
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &placed,
        "layout choices remain a draft"
    );
    h.get_by_label("Apply layout").click();
    h.run_idle();
    let laid_out = app(&mut h).root_project().clone();
    assert_eq!(laid_out.settings.canvas, [1080, 1920]);
    assert_eq!(
        recording_roles(&laid_out, screen_media, camera_media),
        roles
    );
    for id in [roles[1], roles[2]] {
        assert_eq!(
            laid_out.timeline.clip(id),
            placed.timeline.clip(id),
            "layout does not alter an audio part"
        );
    }
    assert_in_sync(&laid_out, &roles);
    assert_eq!(
        laid_out.timeline.resolved_markers(),
        placed.timeline.resolved_markers()
    );

    // A click on the screen part selects it alone: its single-clip tools stay usable.
    show_all_tracks(&mut h);
    app(&mut h).state.timeline.snapping = false;
    let on_screen = clip_pos(&mut h, roles[0], 1.0);
    click_at(&mut h, on_screen);
    assert_eq!(app(&mut h).state.selection, [roles[0]]);
    // Speed commands take the whole recording along through its source clock.
    app(&mut h).state.run(Action::SpeedUp);
    h.run_idle();
    let faster = app(&mut h).root_project().clone();
    assert_in_sync(&faster, &roles);
    assert_eq!(
        faster.timeline.clip(roles[3]).unwrap().speed,
        Speed::from_factor(1.25)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &laid_out, "one undo");

    // Cutting the clicked picture cuts every part, so speeding up either half keeps
    // that half's sounds and webcam with its picture.
    assert_eq!(app(&mut h).state.selection, [roles[0]]);
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    app(&mut h).state.run(Action::Split);
    h.run_idle();
    let cut = app(&mut h).root_project().clone();
    assert_eq!(cut.timeline.all_clip_ids().len(), 8, "every part is cut");
    let screen_track = cut.timeline.find(roles[0]).unwrap().track;
    let right_picture = cut.timeline.tracks[screen_track]
        .clips
        .iter()
        .find(|clip| clip.start == Time::from_seconds(2.0))
        .unwrap()
        .id;
    for half in [right_picture, roles[0]] {
        app(&mut h).state.selection = vec![half];
        app(&mut h).state.run(Action::SpeedUp);
        h.run_idle();
    }
    let faster = app(&mut h).root_project().clone();
    let recording = faster.timeline.clip(roles[0]).unwrap().link;
    assert_eq!(
        faster.timeline.clip(roles[0]).unwrap().end(),
        Time::from_seconds(1.6)
    );
    for seconds in [1.0, 2.0] {
        let at = Time::from_seconds(seconds);
        let shown = faster.timeline.tracks[screen_track]
            .clip_at(at)
            .unwrap()
            .source_time(at);
        let parts: Vec<_> = faster
            .timeline
            .tracks
            .iter()
            .filter_map(|track| track.clip_at(at))
            .filter(|clip| clip.link == recording)
            .collect();
        assert_eq!(parts.len(), 4, "{seconds} s");
        for part in parts {
            assert_eq!(part.source_time(at), shown, "{seconds} s");
        }
    }
    for _ in 0..3 {
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
    }
    assert_eq!(
        app(&mut h).root_project(),
        &laid_out,
        "a cut and two speed steps"
    );

    // Linked by the user (E13), cutting and dragging one part edits all of them.
    app(&mut h).state.selection = roles.to_vec();
    app(&mut h).state.run(Action::LinkSelection);
    h.run_idle();
    let linked = app(&mut h).root_project().clone();
    let link = linked.timeline.clip(roles[0]).unwrap().edit_link;
    assert!(link.is_some());
    assert!(
        roles
            .iter()
            .all(|id| linked.timeline.clip(*id).unwrap().edit_link == link)
    );
    app(&mut h).state.selection = vec![roles[0]];
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    app(&mut h).state.run(Action::Split);
    h.run_idle();
    let split = app(&mut h).root_project().clone();
    assert_eq!(
        split.timeline.all_clip_ids().len(),
        8,
        "cutting one part cuts the linked recording"
    );
    let right: Vec<_> = split
        .timeline
        .clips_recursive()
        .iter()
        .filter(|clip| clip.start == Time::from_seconds(2.0))
        .map(|clip| clip.id)
        .collect();
    assert_eq!(right.len(), 4);
    assert_in_sync(&split, &right);
    let right_link = split.timeline.clip(right[0]).unwrap().edit_link;
    assert!(right_link.is_some() && right_link != link);
    assert!(
        right
            .iter()
            .all(|id| split.timeline.clip(*id).unwrap().edit_link == right_link)
    );
    let right_screen = *right
        .iter()
        .find(|id| {
            split.timeline.clip(**id).unwrap().source
                == placed.timeline.clip(roles[0]).unwrap().source
        })
        .unwrap();
    let from = clip_pos(&mut h, right_screen, 3.0);
    let delta = app(&mut h).state.timeline.pixels_per_second;
    drag_between(&mut h, from, from + egui::vec2(delta, 0.0));
    h.run_idle();
    assert_eq!(app(&mut h).state.selection.len(), 4);
    for id in &right {
        let clip = app(&mut h).root_project().timeline.clip(*id).unwrap();
        assert_eq!(clip.start, Time::from_seconds(3.0));
        assert_eq!(clip.source_in, Time::from_seconds(2.0));
    }
    let marker_times: Vec<_> = app(&mut h)
        .root_project()
        .timeline
        .resolved_markers()
        .iter()
        .map(|marker| marker.time)
        .collect();
    assert_eq!(
        marker_times,
        vec![Time::from_seconds(1.2), Time::from_seconds(3.8)]
    );
    for (expected, what) in [
        (&split, "the four-part drag is one undo"),
        (&linked, "the four-part cut is one undo"),
        (&laid_out, "linking is one undo"),
    ] {
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), expected, "{what}");
    }
    assert_eq!(std::fs::read(&sidecar).unwrap(), original_log);

    // Each language names the parts and the tracks it creates in its own words.
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = harness(language, ThemeChoice::Dark);
        h.run_idle();
        import(&mut h, &screen_path, &sidecar, &camera_path);
        // As `keep_recording_layout`, with the button in this language.
        h.run_steps(2);
        h.get_by_label(&ct_i18n::tr("quick-layout-skip")).click();
        h.run_idle();
        assert!(app(&mut h).state.quick_layout.is_none());
        let (screen_media, camera_media) = media_ids(&mut h, &screen_path, &camera_path);
        let project = app(&mut h).root_project().clone();
        let roles = recording_roles(&project, screen_media, camera_media);
        for (id, key) in roles.iter().zip([
            "recording-part-screen",
            "recording-part-microphone",
            "recording-part-system-audio",
            "recording-part-camera",
        ]) {
            let label = ct_i18n::tr(key);
            let track = project.timeline.find(*id).unwrap().track;
            assert_eq!(project.timeline.tracks[track].name, Some(label.clone()));
            // The clip keeps showing its file name, whatever the UI language.
            assert_eq!(project.timeline.clip(*id).unwrap().name, None);
            assert!(
                h.get_all_by_label(&label).count() >= 1,
                "track header {label}"
            );
        }
        show_all_tracks(&mut h);
        app(&mut h).state.selection = roles.to_vec();
        app(&mut h).state.playhead = Time::from_seconds(1.5);
        run_until(&mut h, |app| app.player.frames_ready());
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-recording-tracks-{suffix}"));
    }
    ct_i18n::set_language(Language::English);
    assert_eq!(std::fs::read(sidecar).unwrap(), original_log);
}

/// Imports the recording with its webcam file and waits for the placement and its
/// layout step.
fn import(
    h: &mut Harness<'static, Option<EditorApp>>,
    screen: &std::path::Path,
    sidecar: &std::path::Path,
    camera: &std::path::Path,
) {
    app(h).import_recording_with_webcam(
        screen.to_path_buf(),
        sidecar.to_path_buf(),
        Some(camera.to_path_buf()),
    );
    run_until(h, |app| {
        app.state.quick_layout.is_some() && !app.media.is_busy() && app.player.frames_ready()
    });
    h.run_steps(2);
}

fn media_ids(
    h: &mut Harness<'static, Option<EditorApp>>,
    screen: &std::path::Path,
    camera: &std::path::Path,
) -> (MediaId, MediaId) {
    let project = app(h).root_project();
    let id = |path: &std::path::Path| {
        project
            .media
            .iter()
            .find(|item| item.path == path)
            .unwrap()
            .id
    };
    (id(screen), id(camera))
}

/// Drags the timeline panel's splitter up, so every track lane is visible.
fn show_all_tracks(h: &mut Harness<'static, Option<EditorApp>>) {
    let panel =
        egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("timeline")).unwrap();
    let splitter = egui::pos2(panel.outer_rect.center().x, panel.outer_rect.top() + 1.0);
    drag_between(h, splitter, splitter - egui::vec2(0.0, 150.0));
    h.run_idle();
}

/// Where the timeline shows `id` at `seconds`.
fn clip_pos(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId, seconds: f64) -> egui::Pos2 {
    let app = app(h);
    let timeline = &app.project().timeline;
    let track = timeline.find(id).unwrap().track;
    app.state
        .timeline
        .screen_pos(Time::from_seconds(seconds), track, timeline.tracks.len())
}

fn click_at(h: &mut Harness<'static, Option<EditorApp>>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run_idle();
}

/// [Screen, microphone, system audio, camera], independent of created track order.
fn recording_roles(project: &Project, screen: MediaId, camera: MediaId) -> [ClipId; 4] {
    use ct_model::media::stream_title;
    let item = project.media(screen).unwrap();
    let stream = |title: &str| {
        item.info
            .audio
            .iter()
            .find(|stream| stream.title.as_deref() == Some(title))
            .unwrap()
            .index
    };
    let (microphone, system) = (
        stream(stream_title::MICROPHONE),
        stream(stream_title::SYSTEM_AUDIO),
    );
    let role = |media, video: bool, audio| {
        let found: Vec<_> = project
            .timeline
            .clips_recursive()
            .into_iter()
            .filter(|clip| match clip.source {
                ClipSource::Media {
                    media: source,
                    video_stream,
                    audio_stream,
                } => source == media && video_stream.is_some() == video && audio_stream == audio,
                _ => false,
            })
            .map(|clip| clip.id)
            .collect();
        assert_eq!(found.len(), 1, "each recorded stream has exactly one part");
        found[0]
    };
    assert_eq!(
        project
            .timeline
            .clips_recursive()
            .iter()
            .filter(|clip| clip.source.has_audio())
            .count(),
        2,
        "the pictures never play a sound twice"
    );
    [
        role(screen, true, None),
        role(screen, false, Some(microphone)),
        role(screen, false, Some(system)),
        role(camera, true, None),
    ]
}

/// The parts share the recording's source clock: same link, start, source time and
/// speed.
fn assert_in_sync(project: &Project, ids: &[ClipId]) {
    let first = project.timeline.clip(ids[0]).unwrap();
    assert!(first.link.is_some());
    for id in ids {
        let clip = project.timeline.clip(*id).unwrap();
        assert_eq!(
            (clip.link, clip.start, clip.source_in, clip.speed),
            (first.link, first.start, first.source_in, first.speed),
            "{id:?}"
        );
    }
}
