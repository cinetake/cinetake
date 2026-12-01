use ct_app::{media_library::MediaLibrary, preview::Preview};
use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};
use egui::Context;
use std::time::{Duration, Instant};

pub struct Fixture {
    directory: tempfile::TempDir,
    pub project: Project,
}

impl Fixture {
    pub fn new() -> Self {
        Self::with_size(super::generated::SIZE)
    }

    pub fn with_size(size: [u32; 2]) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("generated-silent-limit.mkv");
        let info = super::generated::write(&path, size);
        let mut project = Project::default();
        project.settings.canvas = size;
        project.media.push(MediaItem {
            id: MediaId(1),
            path,
            name: "Generated preview limit".into(),
            info: info.clone(),
            cursor: None,
            provenance: None,
        });
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: Some(0),
                        audio_stream: None,
                    },
                    Time::ZERO,
                    Some(info.duration),
                ),
            )
            .unwrap();
        Self { directory, project }
    }

    pub fn open(&self, limit: usize) -> (Context, Preview) {
        let ctx = Context::default();
        ctx.run_ui(
            egui::RawInput {
                max_texture_side: Some(limit),
                ..Default::default()
            },
            |_| {},
        )
        .drop_without_applying_deltas();
        let mut library = MediaLibrary::new_with_cache(&ctx, None);
        library.sync(&self.project);
        wait(|| {
            ctx.run_ui(Default::default(), |ui| library.poll(ui.ctx()))
                .drop_without_applying_deltas();
            !library.is_busy() && !library.is_settling()
        });
        let preview = Preview::open(library.get(MediaId(1)).unwrap(), &ctx).unwrap();
        drop(library);
        (ctx, preview)
    }

    pub fn close(self) {
        self.directory.close().unwrap();
    }
}

pub fn step(ctx: &Context, preview: &mut Preview, limit: Option<usize>) {
    ctx.run_ui(
        egui::RawInput {
            max_texture_side: limit,
            ..Default::default()
        },
        |ui| preview.update(ui.ctx()),
    )
    .drop_without_applying_deltas();
}

pub fn settle(ctx: &Context, preview: &mut Preview, width: usize) {
    wait(|| {
        step(ctx, preview, None);
        assert!(preview.error.is_none(), "{:?}", preview.error);
        preview
            .texture()
            .is_some_and(|texture| texture.size()[0] == width)
    });
}

pub fn wait(mut ready: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < until, "bounded preview did not settle");
        std::thread::yield_now();
    }
}

pub fn serial(preview: &Preview) -> u64 {
    preview.player().current_frame().unwrap().1
}

pub fn check_time(preview: &Preview, at: Time) {
    assert_eq!(preview.player().position(), at);
    assert_eq!(preview.player().current_frame().unwrap().0.pts, at);
    assert!(!preview.player().is_playing());
}
