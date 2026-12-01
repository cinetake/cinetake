//! Explicit silent comparison at the same checked timeline tick on both sides.
//! Uses the normal paused player/scene/compositor, with no editor-player mutation.
use super::{Capture, current, state, state_mut};
use crate::{EditorApp, canvas_render::CanvasRenderer};
use ct_engine::TimelinePlayer;
use ct_engine::composition::{build_scene, scale_scene};
use ct_engine::scene_cache::SceneCache;
use ct_model::{Project, Time};
use egui::{Context, Ui, vec2};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{
    Arc,
    mpsc::{SyncSender, sync_channel},
};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::transcription_review::transcripts::verification;
use crate::transcription_review::worker::SourceSnapshot;

struct Surface {
    project: Arc<Project>,
    player: Option<TimelinePlayer>,
    renderer: CanvasRenderer,
    cache: SceneCache,
}
impl Surface {
    fn new(project: Arc<Project>, time: Time, ctx: &Context, renderer: &CanvasRenderer) -> Self {
        let repaint = ctx.clone();
        let mut player = TimelinePlayer::new(Arc::clone(&project), None, move || {
            repaint.request_repaint()
        });
        player.set_max_texture_dimension(
            renderer
                .gpu_context()
                .device
                .limits()
                .max_texture_dimension_2d,
        );
        player.seek(time);
        let mut cache = SceneCache::new();
        cache.set_max_texture_dimension(
            renderer
                .gpu_context()
                .device
                .limits()
                .max_texture_dimension_2d,
        );
        Self {
            project,
            player: Some(player),
            renderer: renderer.fork(),
            cache,
        }
    }
    fn show(&mut self, ui: &mut Ui, time: Time, label: &'static str) {
        ui.strong(ct_i18n::tr(label));
        let player = self.player.as_mut().expect("active silent player");
        player.update();
        if !player.frames_ready() {
            ui.label(ct_i18n::tr("transcript-cut-pictures-waiting"));
            ui.ctx().request_repaint_after(Duration::from_millis(40));
            return;
        }
        let canvas = self.project.settings.canvas;
        let scale = (ui.available_width() / canvas[0].max(1) as f32)
            .min(180.0 / canvas[1].max(1) as f32)
            .clamp(0.001, 1.0);
        let size = vec2(canvas[0] as f32 * scale, canvas[1] as f32 * scale);
        let target = [
            (size.x * ui.ctx().pixels_per_point()).round().max(1.0) as u32,
            (size.y * ui.ctx().pixels_per_point()).round().max(1.0) as u32,
        ];
        // No output device or audio analysis is opened. Audio-reactive pictures
        // are explicitly refused at admission rather than showing wrong levels.
        let scene = build_scene(
            &self.project,
            time,
            target[0] as f32 / canvas[0].max(1) as f32,
            &mut self.cache,
            |id| player.frame(id),
        );
        if let Some(error) = self.cache.sample_error() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                ct_i18n::tr(crate::ui::scene_sample_error::key(error)),
            );
            return;
        }
        let texture = self.renderer.render(&scale_scene(scene, target));
        if self.renderer.custom_color_error().is_some() {
            ui.label(ct_i18n::tr("transcript-cut-pictures-unavailable"));
            return;
        }
        let response = ui.image((texture, size));
        crate::ui::widgets::accessible_name(&response, &ct_i18n::tr(label));
    }
}

struct Pair {
    before: Surface,
    after: Surface,
    capture: Capture,
    time: Time,
    end: Time,
    files: Vec<(PathBuf, SourceSnapshot)>,
}
impl Pair {
    fn current(&self, app: &EditorApp) -> bool {
        current(app)
            && self.capture.current(app)
            && state(app)
                .plan
                .as_ref()
                .is_some_and(|plan| plan.range == (self.time..self.end))
            && self
                .files
                .iter()
                .all(|(path, snapshot)| snapshot.matches(path))
    }
    fn custody(&mut self) -> Custody {
        Custody {
            _before: self.before.player.take().expect("owned Before player"),
            _after: self.after.player.take().expect("owned After player"),
            _projects: [
                Arc::clone(&self.before.project),
                Arc::clone(&self.after.project),
            ],
            _pin: Arc::clone(&self.capture.pin),
        }
    }
}

// Declaration order keeps both projects and the selected-source read pin alive
// until the existing player Drops have joined their actual decoder retirement.
struct Custody {
    _before: TimelinePlayer,
    _after: TimelinePlayer,
    _projects: [Arc<Project>; 2],
    _pin: Arc<verification::SourcePin>,
}
struct Retirement {
    sender: Option<SyncSender<Custody>>,
    worker: Option<JoinHandle<()>>,
}
impl Retirement {
    fn new(ctx: &Context) -> Result<Self, ()> {
        // Establish the receiver before either player can start native decoding.
        let (sender, receiver) = sync_channel::<Custody>(1);
        let repaint = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("manual-cut-pictures-retire".into())
            .spawn(move || {
                if let Ok(custody) = receiver.recv() {
                    drop(custody);
                }
                repaint.request_repaint();
            })
            .map_err(|_| ())?;
        Ok(Self {
            sender: Some(sender),
            worker: Some(worker),
        })
    }
    fn send(&mut self, custody: Custody) {
        if let Some(sender) = self.sender.take() {
            // Sole send into capacity one. Receiver does no fallible work before
            // recv; source custody moves with both players, never just a thread ID.
            let _ = sender.send(custody);
        }
    }
    fn finished(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }
    fn join(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
pub(super) struct Session {
    pair: Option<Pair>,
    retirement: Option<Retirement>,
}
impl Session {
    pub(super) fn busy(&self) -> bool {
        self.pair.is_some() || self.retirement.is_some()
    }
    pub(super) fn visible(&self) -> bool {
        self.pair.is_some()
    }
    pub(super) fn stop(&mut self) {
        if let Some(mut pair) = self.pair.take() {
            let custody = pair.custody();
            // GPU targets/textures die on the UI. Only silent players, immutable
            // project snapshots and the source pin move to background retirement.
            drop(pair);
            self.retirement
                .as_mut()
                .expect("pre-established retirement owner")
                .send(custody);
        }
    }
    fn poll(&mut self, app: &EditorApp, ctx: &Context) {
        if self.pair.as_ref().is_some_and(|pair| !pair.current(app)) {
            self.stop();
        }
        if self.pair.is_none() && self.retirement.as_ref().is_some_and(Retirement::finished) {
            self.retirement.as_mut().unwrap().join();
            self.retirement = None;
        }
        if self.pair.is_none() && self.retirement.is_some() {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }
    fn show(&mut self, ui: &mut Ui) {
        let Some(pair) = &mut self.pair else {
            return;
        };
        ui.label(ct_i18n::tr!(
            "transcript-cut-pictures-time",
            time = pair.time.clock()
        ));
        ui.label(ct_i18n::tr("transcript-cut-pictures-help"));
        // A vertical pair stays readable on narrow review windows; each target
        // keeps the original project-frame aspect instead of stretching it.
        pair.before
            .show(ui, pair.time, "transcript-cut-picture-before");
        pair.after
            .show(ui, pair.time, "transcript-cut-picture-after");
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
        // Final application teardown may detach this JoinHandle; its receiver
        // continues owning the actual silent-player/source custody until done.
    }
}

fn dependent_files(project: &Project) -> Option<Vec<(PathBuf, SourceSnapshot)>> {
    // Use the normal package dependency walker, including watermark/LUT/custom
    // cursor paths and explicit sidecars; never discover new implicit sidecars.
    let mut snapshot = project.clone();
    let mut paths = BTreeSet::new();
    snapshot.for_each_path_mut(|path| {
        if !path.as_os_str().is_empty() {
            paths.insert(path.clone());
        }
    });
    paths
        .into_iter()
        .map(|path| {
            SourceSnapshot::capture(&path)
                .ok()
                .map(|stamp| (path, stamp))
        })
        .collect()
}
pub(super) fn can_start(app: &EditorApp) -> bool {
    current(app)
        && state(app).plan.is_some()
        && !state(app).visual.busy()
        && app.canvas_renderer.is_some()
        && !app.root_project().uses_audio_levels()
}
pub(super) fn start(app: &mut EditorApp, ctx: &Context) -> bool {
    super::super::update(app, ctx);
    if !can_start(app) {
        return false;
    }
    let capture = state(app).capture.as_ref().unwrap().clone();
    if !capture.source_current() {
        state_mut(app).revoke();
        return false;
    }
    let Some(files) = dependent_files(&capture.project) else {
        state_mut(app).error = Some("transcript-cut-pictures-unavailable");
        return false;
    };
    let mut changed = capture.project.as_ref().clone();
    let plan = state(app).plan.as_ref().unwrap();
    changed.timeline = plan.after.clone();
    if changed.uses_audio_levels() {
        return false;
    }
    let time = plan.range.start;
    let end = plan.range.end;
    let retirement = match Retirement::new(ctx) {
        Ok(value) => value,
        Err(()) => {
            state_mut(app).error = Some("transcript-cut-pictures-unavailable");
            return false;
        }
    };
    // Install the barrier before constructing either decoder or GPU target.
    state_mut(app).visual.retirement = Some(retirement);
    let renderer = app.canvas_renderer.as_ref().unwrap();
    let pair = Pair {
        before: Surface::new(Arc::clone(&capture.project), time, ctx, renderer),
        after: Surface::new(Arc::new(changed), time, ctx, renderer),
        capture,
        time,
        end,
        files,
    };
    state_mut(app).visual.pair = Some(pair);
    state_mut(app).error = None;
    true
}
pub(super) fn stop(app: &mut EditorApp) {
    state_mut(app).visual.stop();
}
pub(super) fn update(app: &mut EditorApp, ctx: &Context) {
    let mut session = std::mem::take(&mut state_mut(app).visual);
    session.poll(app, ctx);
    state_mut(app).visual = session;
}
pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    let mut session = std::mem::take(&mut state_mut(app).visual);
    session.poll(app, ui.ctx());
    session.show(ui);
    state_mut(app).visual = session;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription_review::transcripts::{authority, reviewed_cut, word_selection};
    use ct_model::{Clip, ClipSource, MediaInfo, MediaItem};
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;

    fn ms(value: i64) -> Time {
        Time::from_millis(value)
    }

    #[test]
    fn actual_picture_action_compares_one_tick_and_retires_without_editor_changes() {
        if crate::isolated_ui_test::run() {
            return;
        }
        // Generated solid-color timeline pictures isolate the compositor and
        // cut-time oracle; this case does not claim native video-worker coverage.
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("owned-picture-review-source.bin");
        let bytes = b"owned generated identity; no audio, video or device decoding";
        std::fs::write(&path, bytes).unwrap();
        let mut record = word_selection::tests::record();
        record.analysis.fingerprint = verification::SourcePin::open(&path, &AtomicBool::new(false))
            .unwrap()
            .fingerprint()
            .clone();
        let render_state = egui_kittest::wgpu::create_render_state(
            egui_kittest::wgpu::default_wgpu_setup(),
            Default::default(),
        );
        let gpu = render_state.clone();
        let frame_gpu = render_state.clone();
        let mut h = Harness::builder()
            .with_size(egui::vec2(1000.0, 1000.0))
            .with_pixels_per_point(1.0)
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                render_state,
            ))
            .build_ui_state(
                |ui, app: &mut Option<EditorApp>| {
                    let app = app.get_or_insert_with(|| {
                        let mut project = Project::default();
                        project.settings.canvas = [64, 32];
                        project.media.push(MediaItem {
                            id: record.media,
                            path: path.clone(),
                            name: "Generated identity".into(),
                            cursor: None,
                            info: MediaInfo {
                                duration: ms(2000),
                                container: "generated".into(),
                                video: vec![],
                                audio: vec![record.stream.clone()],
                                file_size: record.analysis.fingerprint.bytes,
                                is_still_image: false,
                            },
                            provenance: None,
                        });
                        project.transcripts.upsert(record.clone(), false).unwrap();
                        for track in &mut project.timeline.tracks {
                            track.magnetic = false;
                        }
                        let selected = project
                            .timeline
                            .insert_clip(
                                0,
                                Clip::new(
                                    ms(3000),
                                    ms(2000),
                                    ClipSource::Media {
                                        media: record.media,
                                        video_stream: None,
                                        audio_stream: Some(record.stream.index),
                                    },
                                    Time::ZERO,
                                    Some(ms(2000)),
                                ),
                            )
                            .unwrap();
                        for (at, color) in [(3000, [255, 0, 0, 255]), (4000, [0, 0, 255, 255])] {
                            project
                                .timeline
                                .insert_clip(
                                    1,
                                    Clip::new(
                                        ms(at),
                                        ms(1000),
                                        ClipSource::Color(color),
                                        Time::ZERO,
                                        None,
                                    ),
                                )
                                .unwrap();
                        }
                        let mut app = EditorApp::new_without_playback(
                            ui.ctx(),
                            crate::app::tests::settings(),
                            None,
                            Some(gpu.clone()),
                        );
                        app.doc = crate::document::Document::new(project, None);
                        app.media.reset_for(app.doc.root_project());
                        app.set_selection(vec![selected]);
                        super::super::super::open(&mut app);
                        super::super::super::select_record(&mut app, record.id);
                        let stamp = authority::Stamp::capture(&app, record.id).unwrap();
                        let pin =
                            verification::SourcePin::open(&path, &AtomicBool::new(false)).unwrap();
                        app.transcription_review.transcripts.verified =
                            Some((stamp, Arc::new(pin)));
                        assert!(reviewed_cut::open(&mut app));
                        assert!(reviewed_cut::set_boundary(
                            &mut app,
                            reviewed_cut::Boundary::Start,
                            ms(3500)
                        ));
                        assert!(reviewed_cut::set_boundary(
                            &mut app,
                            reviewed_cut::Boundary::End,
                            ms(4500)
                        ));
                        app
                    });
                    super::super::super::update(app, ui.ctx());
                    reviewed_cut::show_window(app, ui.ctx());
                    // No swapchain throttles a synthetic harness frame.
                    let submitted = frame_gpu.queue.submit(std::iter::empty());
                    frame_gpu
                        .device
                        .poll(eframe::egui_wgpu::wgpu::PollType::Wait {
                            submission_index: Some(submitted),
                            timeout: Some(Duration::from_secs(10)),
                        })
                        .unwrap();
                },
                None,
            );
        h.run_steps(3);
        let original = h.state().as_ref().unwrap().root_project().clone();
        let history = h.state().as_ref().unwrap().doc.editor.undo_id();
        let playhead = h.state().as_ref().unwrap().state.playhead;
        let range = h.state().as_ref().unwrap().state.timeline.range;
        let player_time = h.state().as_ref().unwrap().player.position();
        let label = ct_i18n::tr("transcript-cut-pictures");
        h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
        h.run_steps(20);
        h.get_by_role_and_label(Role::Button, &label).click();
        h.run_steps(3);
        for (key, expected) in [
            ("transcript-cut-picture-before", [255, 0, 0, 255]),
            ("transcript-cut-picture-after", [0, 0, 255, 255]),
        ] {
            let label = ct_i18n::tr(key);
            h.get_by_role_and_label(Role::Image, &label).scroll_to_me();
            h.run_steps(20);
            let rect = h.get_by_role_and_label(Role::Image, &label).rect();
            assert_eq!(
                rect.width(),
                2.0 * rect.height(),
                "project frame aspect stays 2:1"
            );
            let pixels = h.render().unwrap();
            let center = rect.center();
            assert_eq!(
                pixels.get_pixel(center.x as u32, center.y as u32).0,
                expected
            );
        }
        let ctx = h.ctx.clone();
        let app = h.state_mut().as_mut().unwrap();
        assert_eq!(state(app).visual.pair.as_ref().unwrap().time, ms(3500));
        assert!(!reviewed_cut::set_boundary(
            app,
            reviewed_cut::Boundary::Start,
            ms(3500)
        ));
        assert!(!reviewed_cut::set_context(app, 250));
        assert!(
            state(app).visual.visible(),
            "same-value actions preserve the pair"
        );
        assert_eq!(app.root_project(), &original);
        assert_eq!(app.doc.editor.undo_id(), history);
        assert_eq!(app.state.playhead, playhead);
        assert_eq!(app.state.timeline.range, range);
        assert_eq!(app.player.position(), player_time);
        assert!(!app.player.is_playing());
        reviewed_cut::close(app);
        assert!(!state(app).visual.visible());
        assert!(
            state(app).visual.busy(),
            "close retains actual retirement custody"
        );
        assert!(!reviewed_cut::can_open(app));
        let deadline = Instant::now() + Duration::from_secs(10);
        while state(app).visual.busy() {
            // Global update must retire the pair even with the review hidden.
            super::super::super::update(app, &ctx);
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(reviewed_cut::can_open(app));
        assert_eq!(app.root_project(), &original);
        assert_eq!(app.doc.editor.undo_id(), history);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn generated_ffv1_picture_action_decodes_saved_stream_before_after_and_retires() {
        if crate::isolated_ui_test::run() {
            return;
        }
        let directory =
            crate::test_failure_artifacts::FailureArtifacts::new("ct-manual-cut-pictures-");
        let raw_path = directory.path().join("literal-red-blue.rgb");
        let audio_path = directory.path().join("literal-silence.wav");
        let source_path = directory.path().join("literal-red-blue.mkv");
        let saved_path = directory.path().join("saved-picture-review.ctproj");
        let mut rgb = Vec::with_capacity(20 * 64 * 32 * 3);
        for frame in 0..20 {
            let color = if frame < 10 { [255, 0, 0] } else { [0, 0, 255] };
            for _ in 0..64 * 32 {
                rgb.extend_from_slice(&color);
            }
        }
        std::fs::write(&raw_path, &rgb).unwrap();
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&64_036_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&16_000_u32.to_le_bytes());
        wav.extend_from_slice(&32_000_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&64_000_u32.to_le_bytes());
        wav.resize(64_044, 0);
        std::fs::write(&audio_path, &wav).unwrap();
        // FFV1 in an RGB-capable format preserves the literal red/blue payload;
        // the second explicit input supplies a real saved global audio binding.
        let mut command = std::process::Command::new(crate::ffmpeg_tools::tool("ffmpeg"));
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
                "64x32",
                "-framerate",
                "10",
                "-i",
            ])
            .arg(&raw_path)
            .arg("-i")
            .arg(&audio_path)
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:v",
                "ffv1",
                "-level",
                "3",
                "-pix_fmt",
                "bgr0",
                "-c:a",
                "pcm_s16le",
                "-threads",
                "1",
                "-frames:v",
                "20",
                "-t",
                "2",
                "-map_metadata",
                "-1",
            ])
            .arg(&source_path);
        std::fs::write(
            directory.path().join("fixture-command.txt"),
            format!("{command:?}\n"),
        )
        .unwrap();
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::fs::File::create(directory.path().join("fixture-stdout.log")).unwrap())
            .stderr(std::fs::File::create(directory.path().join("fixture-stderr.log")).unwrap());
        let mut child = command
            .spawn()
            .expect("the configured FFmpeg fixture tool must be available");
        let deadline = Instant::now() + Duration::from_secs(15);
        let result = loop {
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
            result.success(),
            "generated FFV1 fixture: {}",
            std::fs::read_to_string(directory.path().join("fixture-stderr.log")).unwrap()
        );
        let source_path = source_path.canonicalize().unwrap();
        let source_bytes = std::fs::read(&source_path).unwrap();
        let info = ct_media::probe(&source_path).unwrap();
        assert_eq!(info.duration, ms(2000));
        assert_eq!(info.video.len(), 1);
        assert_eq!(info.video[0].index, 0);
        assert_eq!([info.video[0].width, info.video[0].height], [64, 32]);
        assert_eq!(info.video[0].codec, "ffv1");
        // The linked probe exposes the Rust Pixel::BGRZ Debug spelling; the
        // generated FFmpeg stream uses its equivalent bgr0 format name.
        assert_eq!(info.video[0].pixel_format, "bgrz");
        assert_eq!(info.audio.len(), 1);
        assert_eq!(
            (
                info.audio[0].index,
                info.audio[0].channels,
                info.audio[0].sample_rate
            ),
            (1, 1, 16_000)
        );
        let mut record = word_selection::tests::record();
        record.stream = info.audio[0].clone();
        record.analysis.fingerprint =
            verification::SourcePin::open(&source_path, &AtomicBool::new(false))
                .unwrap()
                .fingerprint()
                .clone();
        record.validate().unwrap();
        let mut project = Project::default();
        project.settings.canvas = [64, 32];
        project.media.push(MediaItem {
            id: record.media,
            path: source_path.clone(),
            name: "Literal FFV1 picture source".into(),
            cursor: None,
            info,
            provenance: None,
        });
        project.transcripts.upsert(record.clone(), false).unwrap();
        project.timeline.tracks[0].magnetic = false;
        let selected = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(3000),
                    ms(2000),
                    ClipSource::Media {
                        media: record.media,
                        video_stream: Some(0),
                        audio_stream: Some(1),
                    },
                    Time::ZERO,
                    Some(ms(2000)),
                ),
            )
            .unwrap();
        project.save(&saved_path).unwrap();
        let saved_bytes = std::fs::read(&saved_path).unwrap();
        let render_state = egui_kittest::wgpu::create_render_state(
            egui_kittest::wgpu::default_wgpu_setup(),
            Default::default(),
        );
        let gpu = render_state.clone();
        let frame_gpu = render_state.clone();
        let mut h = Harness::builder()
            .with_size(egui::vec2(1000.0, 1000.0))
            .with_pixels_per_point(1.0)
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                render_state,
            ))
            .build_ui_state(
                |ui, app: &mut Option<EditorApp>| {
                    let app = app.get_or_insert_with(|| {
                        let mut app = EditorApp::new_without_playback(
                            ui.ctx(),
                            crate::app::tests::settings(),
                            None,
                            Some(gpu.clone()),
                        );
                        app.doc = crate::document::Document::open(&saved_path).unwrap();
                        assert_eq!(app.root_project(), &project);
                        app.media.reset_for(app.doc.root_project());
                        app.set_selection(vec![selected]);
                        super::super::super::open(&mut app);
                        super::super::super::select_record(&mut app, record.id);
                        let stamp = authority::Stamp::capture(&app, record.id).unwrap();
                        assert_eq!(stamp.record.stream.index, 1);
                        assert_eq!(stamp.record, record);
                        let pin =
                            verification::SourcePin::open(&source_path, &AtomicBool::new(false))
                                .unwrap();
                        app.transcription_review.transcripts.verified =
                            Some((stamp, Arc::new(pin)));
                        assert!(reviewed_cut::open(&mut app));
                        assert!(reviewed_cut::set_boundary(
                            &mut app,
                            reviewed_cut::Boundary::Start,
                            ms(3500)
                        ));
                        assert!(reviewed_cut::set_boundary(
                            &mut app,
                            reviewed_cut::Boundary::End,
                            ms(4500)
                        ));
                        app
                    });
                    super::super::super::update(app, ui.ctx());
                    reviewed_cut::show_window(app, ui.ctx());
                    let submitted = frame_gpu.queue.submit(std::iter::empty());
                    frame_gpu
                        .device
                        .poll(eframe::egui_wgpu::wgpu::PollType::Wait {
                            submission_index: Some(submitted),
                            timeout: Some(Duration::from_secs(10)),
                        })
                        .unwrap();
                },
                None,
            );
        h.run_steps(3);
        let before = h.state().as_ref().unwrap().root_project().clone();
        let history = h.state().as_ref().unwrap().doc.editor.undo_id();
        let playhead = h.state().as_ref().unwrap().state.playhead;
        let range = h.state().as_ref().unwrap().state.timeline.range;
        let player_time = h.state().as_ref().unwrap().player.position();
        let label = ct_i18n::tr("transcript-cut-pictures");
        h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
        h.run_steps(20);
        h.get_by_role_and_label(Role::Button, &label).click();
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            h.run_steps(1);
            let pair = state(h.state().as_ref().unwrap())
                .visual
                .pair
                .as_ref()
                .unwrap();
            if pair.before.player.as_ref().unwrap().frames_ready()
                && pair.after.player.as_ref().unwrap().frames_ready()
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "both actual silent video players must deliver"
            );
            std::thread::yield_now();
        }
        for (key, after, source_time, color) in [
            (
                "transcript-cut-picture-before",
                false,
                ms(500),
                [255, 0, 0, 255],
            ),
            (
                "transcript-cut-picture-after",
                true,
                ms(1500),
                [0, 0, 255, 255],
            ),
        ] {
            let pair = state(h.state().as_ref().unwrap())
                .visual
                .pair
                .as_ref()
                .unwrap();
            assert_eq!(
                pair.time,
                ms(3500),
                "both surfaces use the exact manual cut start"
            );
            let surface = if after { &pair.after } else { &pair.before };
            let clip = surface.project.timeline.tracks[0]
                .clips
                .iter()
                .find(|clip| clip.start <= pair.time && pair.time < clip.end())
                .unwrap();
            let player = surface.player.as_ref().unwrap();
            assert_eq!(player.position(), pair.time);
            assert_eq!(player.frame_time(clip.id), Some(source_time));
            let frame = player.frame(clip.id).unwrap();
            assert_eq!([frame.width, frame.height], [64, 32]);
            let (pixels, remainder) = frame.rgba.as_chunks::<4>();
            assert!(remainder.is_empty());
            assert!(pixels.iter().all(|pixel| *pixel == color));
            let label = ct_i18n::tr(key);
            h.get_by_role_and_label(Role::Image, &label).scroll_to_me();
            h.run_steps(20);
            let rect = h.get_by_role_and_label(Role::Image, &label).rect();
            assert_eq!(rect.width(), 2.0 * rect.height());
            let rendered = h.render().unwrap();
            let center = rect.center();
            assert_eq!(
                rendered.get_pixel(center.x as u32, center.y as u32).0,
                color
            );
        }
        let ctx = h.ctx.clone();
        let app = h.state_mut().as_mut().unwrap();
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), history);
        assert_eq!(app.state.playhead, playhead);
        assert_eq!(app.state.timeline.range, range);
        assert_eq!(app.player.position(), player_time);
        assert!(!app.player.is_playing());
        stop(app);
        assert!(!state(app).visual.visible());
        assert!(
            state(app).visual.busy(),
            "actual video-player retirement retains its barrier"
        );
        assert!(
            !can_start(app),
            "no replacement pair before retirement is observed"
        );
        let deadline = Instant::now() + Duration::from_secs(15);
        while state(app).visual.busy() {
            super::super::super::update(app, &ctx);
            assert!(Instant::now() < deadline, "actual video players must join");
            std::thread::yield_now();
        }
        assert!(can_start(app));
        reviewed_cut::close(app);
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), history);
        assert_eq!(std::fs::read(&source_path).unwrap(), source_bytes);
        assert_eq!(std::fs::read(&saved_path).unwrap(), saved_bytes);
        assert_eq!(std::fs::read(&raw_path).unwrap(), rgb);
        assert_eq!(std::fs::read(&audio_path).unwrap(), wav);
    }
}
