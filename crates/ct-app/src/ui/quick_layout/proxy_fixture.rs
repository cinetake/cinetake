use super::*;
use ct_engine::preview_sources::PreviewProxy;
use ct_model::{Clip, ClipSource, MediaId, MediaItem};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(super) struct Fixture {
    directory: tempfile::TempDir,
    source: std::path::PathBuf,
    info: ct_model::MediaInfo,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("generated-layout-video.mkv");
        let result = std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg("nullsrc=s=1600x900:r=10:d=1.2,geq=lum='32+N*12':cb=128:cr=128")
            .args(["-an", "-c:v", "ffv1", "-g", "1", "-pix_fmt", "yuv444p"])
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "generated fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let info = ct_media::probe(&source).unwrap();
        assert!(info.audio.is_empty());
        Self {
            directory,
            source,
            info,
        }
    }

    pub(super) fn app(&self, ctx: &Context) -> (EditorApp, State, ClipId) {
        let mut app =
            EditorApp::new_with_audio(ctx, crate::app::tests::settings(), None, None, || None);
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(1),
            path: self.source.clone(),
            name: "Generated layout source".into(),
            info: self.info.clone(),
            cursor: None,
            provenance: None,
        });
        let id = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(1100),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: Some(0),
                        audio_stream: None,
                    },
                    Time::ZERO,
                    Some(self.info.duration),
                ),
            )
            .unwrap();
        app.doc = crate::document::Document::new(project.clone(), None);
        app.player = ct_engine::TimelinePlayer::new(Arc::new(project), None, || {});
        seek(&mut app, Time::from_millis(600));
        open(&mut app, id, None);
        // Opening pauses the main player and invalidates its outstanding request.
        // Establish a delivered capture before testing later owner changes.
        settle(&mut app);
        let state = app.state.quick_layout.take().unwrap();
        (app, state, id)
    }

    pub(super) fn proxy(&self) -> PreviewProxy {
        let path = self.directory.path().join("generated-layout-proxy.mkv");
        let index = ct_media::proxy::generate(
            &self.source,
            0,
            &path,
            ct_media::proxy::Limits {
                max_frames: 100,
                max_output_bytes: 64 * 1024 * 1024,
            },
            &|| false,
            |_| {},
        )
        .unwrap();
        PreviewProxy::new(
            self.source.clone(),
            self.info.clone(),
            0,
            path,
            Arc::new(index),
            Arc::new(()),
        )
        .unwrap()
    }

    pub(super) fn close(self) {
        self.directory
            .close()
            .expect("release generated layout media");
    }
}

pub(super) fn seek(app: &mut EditorApp, at: Time) {
    app.state.playhead = at;
    app.player.seek(at);
    settle(app);
}

pub(super) fn settle(app: &mut EditorApp) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        app.player.update();
        if app.player.frames_ready() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "generated layout frame did not settle"
        );
        std::thread::yield_now();
    }
}

pub(super) fn draw(ctx: &Context, app: &mut EditorApp, state: &mut State) {
    ctx.run_ui(Default::default(), |ui| preview(ui, app, state))
        .textures_delta
        .clear();
}
