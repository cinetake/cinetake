//! Generated video-only input and explicit cursor-log click feedback in mix review.
use super::*;
use crate::{document::Document, silence_review::commands::Command};
use ct_model::{
    cursor::{CursorRecord, MouseButton},
    cursor_effects::ClickSound,
};
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};
use std::process::{Command as Process, Stdio};

struct ClickFixture {
    directory: tempfile::TempDir,
    video: PathBuf,
    log: PathBuf,
    alternate: PathBuf,
    video_bytes: Vec<u8>,
    log_bytes: Vec<u8>,
    alternate_bytes: Vec<u8>,
}
impl ClickFixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let raw = directory.path().join("generated32x32.rgb");
        let video = directory.path().join("video-only.ffv1.mkv");
        let log = directory.path().join("explicit-clicks.jsonl");
        let alternate = directory.path().join("alternate-empty.jsonl");
        let mut rgb = Vec::with_capacity(40 * 32 * 32 * 3);
        for _ in 0..40 * 32 * 32 {
            rgb.extend_from_slice(&[40, 80, 120]);
        }
        std::fs::write(&raw, rgb).unwrap();
        let mut command = Process::new(crate::ffmpeg_tools::tool("ffmpeg"));
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgb24",
                "-video_size",
                "32x32",
                "-framerate",
                "10",
                "-i",
            ])
            .arg(&raw)
            .args([
                "-map",
                "0:v:0",
                "-an",
                "-c:v",
                "ffv1",
                "-level",
                "3",
                "-pix_fmt",
                "bgr0",
                "-threads",
                "1",
                "-frames:v",
                "40",
                "-t",
                "4",
                "-map_metadata",
                "-1",
            ])
            .arg(&video);
        std::fs::write(
            directory.path().join("fixture-command.txt"),
            format!("{command:?}\n"),
        )
        .unwrap();
        let stderr = directory.path().join("fixture-stderr.log");
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&stderr).unwrap());
        let mut child = command
            .spawn()
            .expect("the configured FFmpeg fixture tool must be available");
        let deadline = Instant::now() + Duration::from_secs(15);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                result => {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("generated FFV1 fixture must finish and retire: {result:?}");
                }
            }
        };
        assert!(
            status.success(),
            "generated FFV1 fixture: {}",
            std::fs::read_to_string(&stderr).unwrap()
        );
        let header = CursorRecord::Header {
            version: 1,
            width: 32,
            height: 32,
        };
        let mut log_bytes = Vec::new();
        serde_json::to_writer(&mut log_bytes, &header).unwrap();
        log_bytes.push(b'\n');
        let alternate_bytes = log_bytes.clone();
        for (time, down) in [(1000, true), (1010, false), (3000, true), (3010, false)] {
            serde_json::to_writer(
                &mut log_bytes,
                &CursorRecord::Click {
                    t: ms(time),
                    x: 16.0,
                    y: 16.0,
                    button: MouseButton::Left,
                    down,
                },
            )
            .unwrap();
            log_bytes.push(b'\n');
        }
        std::fs::write(&log, &log_bytes).unwrap();
        std::fs::write(&alternate, &alternate_bytes).unwrap();
        let video_bytes = std::fs::read(&video).unwrap();
        Self {
            directory,
            video,
            log,
            alternate,
            video_bytes,
            log_bytes,
            alternate_bytes,
        }
    }

    fn app(&self, ctx: &Context) -> EditorApp {
        let mut project = Project::default();
        let info = ct_media::probe(&self.video).unwrap();
        assert_eq!(info.duration, ms(4000));
        assert!(info.audio.is_empty(), "no hidden media-audio binding");
        assert_eq!(info.video.len(), 1);
        assert_eq!(info.video[0].index, 0);
        assert_eq!([info.video[0].width, info.video[0].height], [32, 32]);
        assert_eq!(info.video[0].codec, "ffv1");
        project.media.push(MediaItem {
            id: MediaId(1),
            path: self.video.clone(),
            name: "Generated video with explicit click log".into(),
            info,
            cursor: Some(self.log.clone()),
            provenance: None,
        });
        for track in &mut project.timeline.tracks {
            track.magnetic = false;
        }
        let mut clip = Clip::new(
            Time::ZERO,
            ms(4000),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            },
            Time::ZERO,
            Some(ms(4000)),
        );
        clip.cursor.click_sound = Some(ClickSound { volume: 1.0 });
        assert_eq!(project.cursor_path(&clip), Some(self.log.as_path()));
        let selected = project.timeline.insert_clip(0, clip).unwrap();
        let caption = project.timeline.captions.add(
            ms(500),
            ms(3800),
            "Authored caption curves and source clicks stay editable".into(),
        );
        let caption = project.timeline.captions.cue_mut(caption).unwrap();
        caption.fade = Some(CaptionFade::preset(ms(3300)));
        caption.typewriter = Some(CaptionTypewriter::preset(ms(3300)));
        caption.identifier = Some("manual-click-review".into());
        caption.settings = "align:start".into();
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![selected]);
        app.silence_review.composition.settings = Settings {
            threshold_db: -80.0,
            minimum_ms: 200,
            padding_ms: 100,
        };
        // An explicit cursor file queues the existing marker-metadata job.
        // Settle that normal Ready precondition before testing Analyze admission.
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            app.media.poll(ctx);
            let status = &app.media.get(MediaId(1)).unwrap().status;
            if *status == crate::media_library::EntryStatus::Ready {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "generated video/cursor metadata must become Ready: {status:?}"
            );
            std::thread::yield_now();
        }
        app
    }

    fn unchanged(&self) {
        assert_eq!(std::fs::read(&self.video).unwrap(), self.video_bytes);
        assert_eq!(std::fs::read(&self.log).unwrap(), self.log_bytes);
        assert_eq!(
            std::fs::read(&self.alternate).unwrap(),
            self.alternate_bytes
        );
    }
}

fn expected_ranges() -> [Range<Time>; 3] {
    [ms(100)..ms(900), ms(1130)..ms(2900), ms(3130)..ms(3900)]
}
fn accepted(app: &EditorApp, fixture: &ClickFixture) {
    assert_eq!(
        app.silence_review.composition.phase,
        Phase::Ready,
        "{:?}",
        app.silence_review.composition.error
    );
    assert_eq!(ranges(app), expected_ranges());
    let report = app.silence_review.composition.report.as_ref().unwrap();
    assert_eq!(report.rendered_frames, 192_000);
    assert_eq!(
        report.source_files.len(),
        2,
        "video plus explicit cursor log"
    );
    for path in [&fixture.video, &fixture.log] {
        assert!(
            report
                .source_files
                .iter()
                .any(|source| &source.path == path)
        );
    }
    assert!(report.source_files.iter().all(|source| source.current()));
}
fn await_report(app: &mut EditorApp, ctx: &Context, fixture: &ClickFixture) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.silence_review.composition.phase == Phase::Pending {
        super::super::super::runtime::update(app, ctx);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    accepted(app, fixture);
}
fn await_retirement(app: &mut EditorApp, ctx: &Context) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.silence_review.composition.task.is_some() {
        super::super::super::runtime::update(app, ctx);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
}

#[test]
fn actual_video_only_click_mix_review_excludes_pulses_and_applies_one_explicit_cut() {
    if crate::isolated_ui_test::run() {
        return;
    }
    // Pre-run numeric oracle: each unchanged 25 ms Left pulse exceeds -80 dB
    // in exactly three 10 ms windows (peaks .1030/.0715/.00245), then is zero.
    // Down events at 1/3 s give the literal padded cuts above; no inferred words.
    let fixture = ClickFixture::new();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 1400.0))
        .build_ui_state(
            |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| fixture.app(ui.ctx()));
                super::super::super::runtime::update(app, ui.ctx());
                super::super::panel::show(ui, app);
            },
            None,
        );
    h.run_steps(3);
    let before = history(h.state().as_ref().unwrap());
    let authored_cursor = before.0.timeline.tracks[0].clips[0].cursor.clone();
    assert!(can_start(h.state().as_ref().unwrap()));
    h.get_by_label(&ct_i18n::tr("composition-silence-title"))
        .click();
    h.run_steps(20);
    let _ = h.get_by_label(&ct_i18n::tr("composition-silence-limits"));
    let analyze = Command::CompositionAnalyze.label();
    h.get_by_role_and_label(Role::Button, &analyze)
        .scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &analyze).click();
    h.run_steps(3);
    let deadline = Instant::now() + Duration::from_secs(20);
    while h.state().as_ref().unwrap().silence_review.composition.phase == Phase::Pending {
        h.run_steps(1);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    accepted(h.state().as_ref().unwrap(), &fixture);
    assert_eq!(history(h.state().as_ref().unwrap()), before);
    let select = ct_i18n::tr!(
        "composition-silence-select",
        start = ms(1130).clock(),
        end = ms(2900).clock()
    );
    h.get_by_role_and_label(Role::Button, &select)
        .scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &select).click();
    h.run_steps(3);
    assert_eq!(
        current_cut(h.state().as_ref().unwrap()),
        Ok(ms(1130)..ms(2900))
    );
    assert_eq!(history(h.state().as_ref().unwrap()), before);
    let mut expected = before.0.clone();
    expected
        .timeline
        .delete_range(ms(1130), ms(2900), None, true)
        .unwrap();
    let apply = Command::CompositionApply.label();
    h.get_by_role_and_label(Role::Button, &apply).scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &apply).click();
    h.run_steps(3);
    let app = h.state_mut().as_mut().unwrap();
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.root_project().media, before.0.media);
    assert_eq!(app.project().timeline.tracks[0].clips.len(), 2);
    for clip in &app.project().timeline.tracks[0].clips {
        assert_eq!(clip.cursor, authored_cursor);
        assert!(matches!(
            clip.source,
            ClipSource::Media {
                video_stream: Some(0),
                audio_stream: None,
                ..
            }
        ));
    }
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    let path = fixture
        .directory
        .path()
        .join("reviewed-video-clicks.ctproj");
    app.doc.save_as(&path).unwrap();
    assert_eq!(Document::open(&path).unwrap().root_project(), &expected);
    fixture.unchanged();
}

#[test]
fn changed_click_log_and_source_undo_cannot_reuse_accepted_mix_review() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = ClickFixture::new();
    let ctx = Context::default();
    for changed_log in [true, false] {
        let mut app = fixture.app(&ctx);
        assert!(start(&mut app, &ctx));
        await_report(&mut app, &ctx, &fixture);
        assert!(select(&mut app, 1));
        if changed_log {
            // A valid extra record changes observed file length independently of
            // editor revision; source metadata, rather than stale owner, must refuse.
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&fixture.log)
                .unwrap();
            serde_json::to_writer(
                &mut file,
                &CursorRecord::Key {
                    t: ms(3500),
                    keys: "Generated".into(),
                },
            )
            .unwrap();
            file.write_all(b"\n").unwrap();
            drop(file);
        } else {
            let original = app.root_project().clone();
            app.edit("Use another generated cursor log", |project| {
                project.media[0].cursor = Some(fixture.alternate.clone());
                Ok(())
            })
            .unwrap();
            assert!(app.doc.editor.undo());
            assert_eq!(app.root_project(), &original);
            assert!(app.doc.editor.can_redo());
        }
        let before = history(&app);
        assert!(!apply(&mut app));
        assert_eq!(
            history(&app),
            before,
            "refusal preserves both history directions"
        );
        await_retirement(&mut app, &ctx);
        if changed_log {
            std::fs::write(&fixture.log, &fixture.log_bytes).unwrap();
        }
        fixture.unchanged();
    }
}
