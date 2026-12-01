//! Immutable caption-draft pictures on a separate paused, silent normal player.
//! The parent checks editor/source/draft authority before every poll and show.
use crate::canvas_render::CanvasRenderer;
use crate::transcription_review::transcripts::verification;
use crate::transcription_review::worker::SourceSnapshot;
use ct_engine::TimelinePlayer;
use ct_engine::composition::{build_scene, scale_scene};
use ct_engine::scene_cache::SceneCache;
use ct_model::{Project, Time};
use egui::{Context, Ui, vec2};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::AtomicBool,
    mpsc::{SyncSender, sync_channel},
};
use std::thread::JoinHandle;
use std::time::Duration;

const IMAGE: &str = "transcript-captions-preview-image";
const WAITING: &str = "transcript-captions-preview-waiting";
const UNAVAILABLE: &str = "transcript-captions-preview-unavailable";

struct Dependencies {
    files: Vec<(PathBuf, SourceSnapshot)>,
    selected: PathBuf,
}
impl Dependencies {
    fn capture(project: &Project, pin: &verification::SourcePin) -> Option<Self> {
        // The package walker includes all explicit media/cursor/LUT/custom cursor/
        // watermark paths, including nested and unused media. No sidecar discovery.
        // This existing walker needs a mutable view: the clone is input-sized.
        let mut snapshot = project.clone();
        let mut paths = BTreeSet::new();
        snapshot.for_each_path_mut(|path| {
            if !path.as_os_str().is_empty() {
                paths.insert(path.clone());
            }
        });
        let files = paths
            .into_iter()
            .map(|path| {
                SourceSnapshot::capture(&path)
                    .ok()
                    .map(|stamp| (path, stamp))
            })
            .collect::<Option<Vec<_>>>()?;
        // The selected read pin must actually belong to this immutable project.
        let selected = files
            .iter()
            .find(|(_, snapshot)| snapshot == pin.snapshot())?
            .0
            .clone();
        let dependencies = Self { files, selected };
        dependencies.current(pin).then_some(dependencies)
    }
    fn current(&self, pin: &verification::SourcePin) -> bool {
        self.files.iter().all(|(path, stamp)| stamp.matches(path))
            && pin.verify(&self.selected, &AtomicBool::new(false)).is_ok()
    }
}

struct Surface {
    project: Arc<Project>,
    pin: Arc<verification::SourcePin>,
    files: Dependencies,
    player: Option<TimelinePlayer>,
    renderer: CanvasRenderer,
    cache: SceneCache,
    time: Time,
}
impl Surface {
    fn resources_ready(&mut self) -> bool {
        // Fail closed on resource errors for which the normal caches expose
        // status, instead of presenting their usual fallback as the draft picture.
        for item in &self.project.media {
            if let Some(path) = &item.cursor
                && ct_model::cursor::CursorTrack::load(path).is_err()
            {
                return false;
            }
        }
        for clip in self.project.timeline.clips_recursive() {
            if let Some(filter) = &clip.effects.lut
                && self.cache.lut_status(&filter.path).is_err()
            {
                return false;
            }
            if let Some(replacement @ ct_model::cursor_edit::CursorReplacement::Custom { .. }) =
                &clip.cursor.replacement
                && self.cache.cursor_assets.image(replacement).is_err()
            {
                return false;
            }
        }
        if let Some(watermark) = &self.project.settings.watermark
            && watermark.enabled
            && self.cache.watermark.status(&watermark.path).is_err()
        {
            return false;
        }
        self.files.current(&self.pin)
    }
    fn start_player(&mut self, ctx: &Context, texture_limit: u32) {
        let repaint = ctx.clone();
        self.player = Some(TimelinePlayer::new(
            Arc::clone(&self.project),
            None,
            move || repaint.request_repaint(),
        ));
        // Install custody on the surface before seek can start a video worker.
        let player = self.player.as_mut().expect("installed silent player");
        player.set_max_texture_dimension(texture_limit);
        player.seek(self.time);
    }
    fn show(&mut self, ui: &mut Ui) -> Result<(), &'static str> {
        let player = self.player.as_mut().ok_or(UNAVAILABLE)?;
        player.update();
        if !player.frames_ready() {
            // Normal TimelinePlayer logs decoder failures but exposes no typed
            // failure getter. Until ready, remain Waiting and publish no partial
            // composite; there is no invented timeout/decode-success guarantee.
            ui.label(ct_i18n::tr(WAITING));
            ui.ctx().request_repaint_after(Duration::from_millis(40));
            return Ok(());
        }
        let canvas = self.project.settings.canvas;
        let scale = (ui.available_width().max(1.0) / canvas[0] as f32)
            .min(240.0 / canvas[1] as f32)
            .min(1.0);
        let size = vec2(canvas[0] as f32 * scale, canvas[1] as f32 * scale);
        let points = ui.ctx().pixels_per_point();
        if !size.is_finite()
            || size.x <= 0.0
            || size.y <= 0.0
            || !points.is_finite()
            || points <= 0.0
        {
            return Err(UNAVAILABLE);
        }
        let limit = self
            .renderer
            .gpu_context()
            .device
            .limits()
            .max_texture_dimension_2d;
        let target = [
            (size.x * points).round().max(1.0).min(limit as f32) as u32,
            (size.y * points).round().max(1.0).min(limit as f32) as u32,
        ];
        let scene = build_scene(
            &self.project,
            self.time,
            target[0] as f32 / canvas[0] as f32,
            &mut self.cache,
            |id| player.frame(id),
        );
        if let Some(error) = self.cache.sample_error() {
            return Err(match error {
                ct_engine::scene_cache::SceneSampleError::Lottie(_) => UNAVAILABLE,
                _ => crate::ui::scene_sample_error::key(error),
            });
        }
        let texture = self.renderer.render(&scale_scene(scene, target));
        if self.renderer.custom_color_error().is_some() || !self.files.current(&self.pin) {
            return Err(UNAVAILABLE);
        }
        let response = ui.image((texture, size));
        crate::ui::widgets::accessible_name(&response, &ct_i18n::tr(IMAGE));
        Ok(())
    }
    fn custody(&mut self) -> Custody {
        Custody {
            _player: self.player.take(),
            _project: Arc::clone(&self.project),
            _pin: Arc::clone(&self.pin),
        }
    }
}

// Field order keeps project/source custody until TimelinePlayer::Drop joins its
// actual workers. GPU renderer/cache never move away from their UI owner.
struct Custody {
    _player: Option<TimelinePlayer>,
    _project: Arc<Project>,
    _pin: Arc<verification::SourcePin>,
}
struct Retirement {
    sender: Option<SyncSender<Custody>>,
    worker: Option<JoinHandle<()>>,
}
impl Retirement {
    fn new(ctx: &Context) -> Result<Self, ()> {
        let (sender, receiver) = sync_channel::<Custody>(1);
        let repaint = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("transcript-caption-preview-retire".into())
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
            // Sole send into an empty capacity-one channel. Its receiver was
            // established before any player/native work could be created.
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
    active: Option<Surface>,
    retirement: Option<Retirement>,
    error: Option<&'static str>,
}
impl Session {
    pub(super) fn busy(&self) -> bool {
        self.active.is_some() || self.retirement.is_some()
    }
    pub(super) fn visible(&self) -> bool {
        self.active.is_some()
    }
    pub(super) fn error(&self) -> Option<&'static str> {
        self.error
    }
    fn retire(&mut self) {
        if let Some(mut surface) = self.active.take() {
            let custody = surface.custody();
            drop(surface); // UI-owned GPU resources retire here, without the player.
            self.retirement
                .as_mut()
                .expect("pre-established retirement")
                .send(custody);
        }
    }
    pub(super) fn stop(&mut self) {
        self.error = None;
        self.retire();
    }
    fn fail(&mut self) {
        self.fail_with(UNAVAILABLE);
    }
    fn fail_with(&mut self, error: &'static str) {
        self.retire();
        self.error = Some(error);
    }
    pub(super) fn poll(&mut self, ctx: &Context) {
        if self
            .active
            .as_ref()
            .is_some_and(|surface| !surface.files.current(&surface.pin))
        {
            self.fail();
        }
        if self.active.is_none() && self.retirement.as_ref().is_some_and(Retirement::finished) {
            self.retirement.as_mut().unwrap().join();
            self.retirement = None;
        }
        if self.active.is_none() && self.retirement.is_some() {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }
    pub(super) fn start(
        &mut self,
        project: Arc<Project>,
        time: Time,
        pin: Arc<verification::SourcePin>,
        ctx: &Context,
        renderer: &CanvasRenderer,
    ) -> bool {
        if self.busy() {
            return false;
        }
        self.error = None;
        if time < Time::ZERO
            || project.settings.canvas.contains(&0)
            || project.validate_media_references().is_err()
            || project.uses_audio_levels()
            || !project.missing_media().is_empty()
            || !project.missing_cursor_files().is_empty()
            || !project.missing_effect_files().is_empty()
        {
            self.fail();
            return false;
        }
        let Some(files) = Dependencies::capture(&project, &pin) else {
            self.fail();
            return false;
        };
        let Ok(retirement) = Retirement::new(ctx) else {
            self.fail();
            return false;
        };
        self.retirement = Some(retirement);
        let texture_limit = renderer
            .gpu_context()
            .device
            .limits()
            .max_texture_dimension_2d;
        let mut cache = SceneCache::new();
        cache.set_max_texture_dimension(texture_limit);
        // Install ownership before resource decoding, player construction or seek.
        self.active = Some(Surface {
            project,
            pin,
            files,
            player: None,
            renderer: renderer.fork(),
            cache,
            time,
        });
        if !self.active.as_mut().unwrap().resources_ready() {
            self.fail();
            return false;
        }
        self.active
            .as_mut()
            .unwrap()
            .start_player(ctx, texture_limit);
        ctx.request_repaint();
        true
    }
    pub(super) fn show(&mut self, ui: &mut Ui) {
        self.poll(ui.ctx());
        if let Some(error) = self
            .active
            .as_mut()
            .and_then(|surface| surface.show(ui).err())
        {
            self.fail_with(error);
        }
        if let Some(error) = self.error {
            ui.colored_label(ui.visuals().error_fg_color, ct_i18n::tr(error));
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.retire();
        // Dropping the handle detaches its already-owned receiver. It keeps the
        // actual players/project/pin alive through retirement, never UI-thread join.
    }
}

#[cfg(test)]
mod tests;
