//! Plays the project timeline: one video worker per visible clip, the audio mixer and
//! the playback clock. The UI asks for the current frame of each clip and composes
//! them with [`crate::composition::build_scene`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Sender, unbounded};
use ct_audio::{AudioOutput, AudioSink};
use ct_model::{ClipId, ClipSource, FrameRate, Project, Time};
use ct_render::ImageData;

use crate::clock::PlaybackClock;
use crate::composition::SourceMap;
use crate::freeze_region::StillPatch;
use crate::mixer::{self, MixerCmd};
use crate::preview_sources::{PreviewEvent, PreviewProxy, PreviewSources};

mod preview;
use crate::video_worker::{Pace, QueuedFrame, Repaint, VideoWorker};

/// Clips starting within this time are prepared ahead so their first frame is ready.
const PREROLL: Time = Time::from_millis(600);
/// Updates a delivered frame keeps the player settling: every decoder delivery asks the
/// UI for a repaint, and egui runs two frames for each immediate repaint request, so
/// the frames a delivery asked for may still be running after it is shown.
const SETTLE_UPDATES: u8 = 2;
/// A clip played faster than normal is restarted at the playhead when its picture
/// lags the media time by more than this (or four of its frame steps)...
const RESYNC_LAG: Time = Time::from_millis(500);
/// ...at most this often.
const RESYNC_EVERY: Duration = Duration::from_millis(500);

/// Decoding state of one clip.
struct ClipVideo {
    worker: VideoWorker,
    max_size: Option<(u32, u32)>,
    /// Identity of the clip contents the worker was created for (media, stream).
    source: ClipSource,
    /// The file it decodes: media ids restart in every project, and media can be
    /// relinked.
    path: PathBuf,
    proxy: Option<PreviewProxy>,
    generation: u64,
    /// Last source time requested while paused (or where playing started).
    requested: Option<Time>,
    playing: bool,
    /// How the playing worker maps timeline to media time; when the clip's mapping
    /// changes, the worker is restarted.
    map: Option<SourceMap>,
    /// The worker plays at the export's frame times (faster than normal).
    paced: bool,
    /// When the worker last started playing.
    started: Instant,
    /// The freeze region the worker pastes into its frames.
    patch: Option<StillPatch>,
    next: Option<QueuedFrame>,
    current: Option<ImageData>,
    current_pts: Time,
    /// Generation of the current picture.
    current_generation: u64,
}

/// Where playing a clip from timeline time `t` starts: the media time of its first
/// picture and, for clips faster than normal, the pace of the frames after it. The clip
/// is drawn from `span.0` until `span.1`; `paused` is the media time of the picture it
/// shows before playing, if any.
///
/// Paced clips start with the picture export shows at the project frame that contains
/// `t` and show each later one from its project frame on, never earlier. A clip that
/// starts between two project frames starts with the picture of its first one, so it
/// shows no media from before its in point. A paused picture later than the starting
/// one (paused between two project frames) stays until the next frame is due, so
/// playing on never steps back. A clip drawn at no project frame keeps the picture at
/// `t`.
fn start_of_play(
    map: &SourceMap,
    rate: FrameRate,
    t: Time,
    span: (Time, Time),
    paused: Option<Time>,
) -> (Time, Option<Pace>) {
    if map.factor() <= 1.0 || map.image {
        return (map.at(t), None);
    }
    let (from, until) = span;
    let first = rate.frame_at(t).max(rate.frame_at(rate.snap_ceil(from)));
    let at = rate.time_of_frame(first);
    let mut st = map.at(if at < until { at } else { t });
    if let Some(paused) = paused.filter(|&p| p > st && p <= map.at(t)) {
        st = paused;
    }
    let pace = Pace {
        map: map.clone(),
        rate,
        first: first + 1,
    };
    (st, Some(pace))
}

impl ClipVideo {
    fn new(worker: VideoWorker, source: ClipSource, path: PathBuf) -> Self {
        Self {
            worker,
            max_size: None,
            source,
            path,
            proxy: None,
            generation: 0,
            requested: None,
            playing: false,
            map: None,
            paced: false,
            started: Instant::now(),
            patch: None,
            next: None,
            current: None,
            current_pts: Time::ZERO,
            current_generation: 0,
        }
    }

    /// Starts playing at timeline time `t` (see [`start_of_play`]); the clip is drawn
    /// during `span`. Clips faster than normal play the frames export shows.
    fn play(&mut self, map: SourceMap, rate: FrameRate, t: Time, span: (Time, Time)) {
        self.generation += 1;
        self.next = None;
        // A restart while playing (after falling behind) has no paused picture.
        let paused = self.requested.filter(|_| !self.playing);
        let (st, pace) = start_of_play(&map, rate, t, span, paused);
        self.paced = pace.is_some();
        self.worker.play_from(st, self.generation, pace);
        self.map = Some(map);
        self.playing = true;
        self.requested = Some(st);
        self.started = Instant::now();
    }

    /// Whether a paced worker that decodes every frame fell behind the media time `st`
    /// (see [`behind`]); only once it delivered a picture since it started. A worker
    /// showing keyframes skips ahead on its own: restarting it would only discard the
    /// keyframe it is decoding.
    fn lags(&self, st: Time, rate: FrameRate) -> bool {
        let Some(map) = self
            .map
            .as_ref()
            .filter(|_| self.paced && self.playing && !self.worker.shows_keyframes())
        else {
            return false;
        };
        self.current.is_some()
            && self.current_generation == self.generation
            && behind(
                st - self.current_pts,
                Time::from_seconds(map.factor() * rate.frame_duration().as_seconds()),
                self.next.is_some(),
                self.started.elapsed(),
            )
    }
}

/// Workers of clips no longer decoded, until their threads have finished: closing a
/// decoder and its threads can take a while, and the clips still shown do not wait for
/// it.
#[derive(Default)]
struct Closing(Vec<VideoWorker>);

impl Closing {
    fn add(&mut self, mut worker: VideoWorker) {
        worker.stop();
        self.0.push(worker);
    }

    /// Drops the workers whose threads have finished (which then does not wait).
    fn reap(&mut self) {
        self.0.retain(|worker| !worker.is_finished());
    }
}

/// Whether a playing worker fell behind: its picture lags the media time by `lag`,
/// more than [`RESYNC_LAG`] or four of its frame steps (`step`, media time per project
/// frame), nothing newer is `waiting` in its queue, and it has played for `played`, at
/// least [`RESYNC_EVERY`].
fn behind(lag: Time, step: Time, waiting: bool, played: Duration) -> bool {
    !waiting && lag > RESYNC_LAG.max(step * 4) && played >= RESYNC_EVERY
}

pub struct TimelinePlayer {
    project: Arc<Project>,
    analysis: crate::audio_analysis::AudioAnalysis,
    clock: PlaybackClock,
    audio_out: Option<AudioOutput>,
    mixer: Option<Sender<MixerCmd>>,
    mixer_thread: Option<JoinHandle<()>>,
    videos: HashMap<ClipId, ClipVideo>,
    closing: Closing,
    max_frame_size: Option<(u32, u32)>,
    max_texture_dimension: u32,
    repaint: Repaint,
    muted: bool,
    /// Updates still to run for frames delivered lately (see [`SETTLE_UPDATES`]).
    settling: u8,
    preview: preview::State,
}

impl TimelinePlayer {
    /// `audio`: output device (drives the clock); `None` plays silently on a wall clock.
    pub fn new(
        project: Arc<Project>,
        audio: Option<(AudioOutput, AudioSink)>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let analysis = crate::audio_analysis::AudioAnalysis::new();
        let (audio_out, mixer, mixer_thread) = match audio {
            Some((output, sink)) => {
                let (tx, rx) = unbounded();
                let project = project.clone();
                let selected = analysis.clone();
                let thread = std::thread::Builder::new()
                    .name("audio-mixer".into())
                    .spawn(move || {
                        mixer::run_with_analysis(project, Time::ZERO, sink, rx, selected)
                    })
                    .expect("spawning the audio mixer");
                (Some(output), Some(tx), Some(thread))
            }
            None => (None, None, None),
        };
        let clock = PlaybackClock::new(audio_out.as_ref().map(AudioOutput::sample_rate));
        Self {
            project,
            analysis,
            clock,
            audio_out,
            mixer,
            mixer_thread,
            videos: HashMap::new(),
            closing: Closing::default(),
            max_frame_size: None,
            max_texture_dimension: crate::media_demand::MAX_EDGE,
            repaint: Arc::new(repaint),
            muted: false,
            settling: 0,
            preview: preview::State::default(),
        }
    }

    /// Silences playback without changing its timing (e.g. while a narration is
    /// recorded, so the microphone does not pick up the timeline).
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if let Some(out) = &self.audio_out {
            out.set_volume(if muted { 0.0 } else { 1.0 });
        }
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    fn played_frames(&self) -> u64 {
        self.audio_out
            .as_ref()
            .map_or(0, AudioOutput::played_frames)
    }

    pub fn position(&self) -> Time {
        self.clock.now(self.played_frames())
    }

    pub fn is_playing(&self) -> bool {
        self.clock.is_playing()
    }

    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }

    /// Replaces the project (after edits or with another one). Workers of clips whose
    /// source or file changed are recreated, playing workers of clips whose mapping to
    /// media time changed restart; the audio mixer restarts at the current position.
    pub fn set_project(&mut self, project: Arc<Project>) {
        let requests = crate::nested::frames(&project, self.position());
        let gone = self.videos.extract_if(|id, video| {
            !requests
                .iter()
                .find(|request| request.id == *id)
                .is_some_and(|request| {
                    let clip = request.clip;
                    clip.source == video.source
                        && clip
                            .source
                            .media_id()
                            .and_then(|m| project.media(m))
                            .is_some_and(|item| item.path == video.path)
                })
        });
        for (_, video) in gone {
            self.closing.add(video.worker);
        }
        for (id, video) in &mut self.videos {
            // Clip timing may have changed: re-request frames.
            video.requested = None;
            let map = requests
                .iter()
                .find(|request| request.id == *id)
                .map(|request| request.map.clone());
            if video.playing && map != video.map {
                // `update` starts it again with the new mapping.
                video.worker.pause();
                video.playing = false;
            }
        }
        self.project = project;
        self.reconcile_preview_sources();
        let position = self.position();
        if let Some(mixer) = &self.mixer {
            let _ = mixer.send(MixerCmd::Project(self.project.clone(), position));
        }
    }

    /// The analysis context selected for this player's source snapshot.
    pub fn audio_analysis(&self) -> &crate::audio_analysis::AudioAnalysis {
        &self.analysis
    }

    /// Explicit replacement of source bytes, including an unchanged model/path.
    /// Native resources retire on their workers; this does not wait for readiness.
    pub fn reload_sources(&mut self, project: Arc<Project>) {
        let at = self.position();
        // A same-value source refresh cannot inherit an old proxy association.
        self.preview = preview::State::default();
        self.analysis = crate::audio_analysis::AudioAnalysis::new();
        for (_, video) in self.videos.drain() {
            self.closing.add(video.worker);
        }
        self.project = project;
        if let Some(mixer) = &self.mixer {
            let _ = mixer.send(MixerCmd::ReloadSources {
                project: self.project.clone(),
                at,
                analysis: self.analysis.clone(),
            });
        }
        self.settling = SETTLE_UPDATES;
    }

    pub fn play(&mut self) {
        if self.is_playing() {
            return;
        }
        let end = self.project.timeline.end();
        if end > Time::ZERO && self.position() >= end {
            self.seek(Time::ZERO);
        }
        let played = self.played_frames();
        self.clock.play(played);
        if let Some(out) = &self.audio_out {
            out.set_paused(false);
        }
    }

    pub fn pause(&mut self) {
        let played = self.played_frames();
        self.clock.pause(played);
        if let Some(out) = &self.audio_out {
            out.set_paused(true);
        }
        for video in self.videos.values_mut() {
            if video.playing {
                video.worker.pause();
                video.playing = false;
            }
            video.requested = None;
        }
    }

    pub fn toggle(&mut self) {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }

    pub fn seek(&mut self, t: Time) {
        let t = t.clamp_min(Time::ZERO);
        let played = self.played_frames();
        self.clock.seek(t, played);
        for video in self.videos.values_mut() {
            video.requested = None;
            video.playing = false;
            video.worker.pause();
        }
        if let Some(mixer) = &self.mixer {
            let _ = mixer.send(MixerCmd::Seek(t));
        }
    }

    /// Limits decoded frame sizes (preview: the canvas size in physical pixels).
    pub fn set_max_frame_size(&mut self, size: Option<(u32, u32)>) {
        self.max_frame_size = size;
    }

    /// Hardware bound used when a camera needs more detail than the preview target.
    pub fn set_max_texture_dimension(&mut self, limit: u32) {
        self.max_texture_dimension = limit;
    }

    /// Advances decoding to the current position. Call once per UI frame.
    pub fn update(&mut self) -> Time {
        let end = self.project.timeline.end();
        if self.is_playing() && self.position() >= end {
            self.pause();
            let played = self.played_frames();
            self.clock.seek(end, played);
        }
        let t = self.position();
        let playing = self.is_playing();

        // Clips to decode: visible now, plus clips about to start while playing.
        let project = self.project.clone();
        let rate = project.settings.frame_rate;
        let camera_sizes = self.max_frame_size.map_or_else(HashMap::new, |size| {
            let canvas = project.settings.canvas;
            crate::media_demand::for_project(
                &project,
                t,
                [
                    size.0 as f32 / canvas[0].max(1) as f32,
                    size.1 as f32 / canvas[1].max(1) as f32,
                ],
                size,
                self.max_texture_dimension,
            )
        });
        let requests = if playing {
            crate::nested::frames_ahead(&project, t, PREROLL)
        } else {
            crate::nested::frames(&project, t)
        };
        let wanted: Vec<_> = requests.iter().map(|request| request.id).collect();
        let mut delivered = false;
        for (_, video) in self.videos.extract_if(|id, _| !wanted.contains(id)) {
            self.closing.add(video.worker);
        }
        self.closing.reap();
        let mut failures = Vec::new();

        for request in requests {
            let id = request.id;
            let clip = request.clip;
            // When the clip is drawn; clips about to start are not drawn yet.
            let span = request.span;
            let visible = span.0 <= t;
            let ClipSource::Media {
                media,
                video_stream,
                ..
            } = &clip.source
            else {
                continue;
            };
            let Some(item) = project.media(*media) else {
                continue;
            };
            let proxy = self.preview.resolve(&item.path, &item.info, *video_stream);
            let video = self.videos.entry(id).or_insert_with(|| {
                let worker = VideoWorker::spawn_with_proxy(
                    item.path.clone(),
                    *video_stream,
                    proxy.clone(),
                    self.repaint.clone(),
                );
                let mut video = ClipVideo::new(worker, clip.source.clone(), item.path.clone());
                video.proxy = proxy;
                video
            });
            let max_size = camera_sizes.get(&id).copied().or(self.max_frame_size);
            if video.max_size != max_size {
                video.worker.set_max_size(max_size);
                video.max_size = max_size;
                video.requested = None;
                if video.playing {
                    video.worker.pause();
                    video.playing = false;
                }
                // The seek/play below changes generation, rejecting old-sized frames.
            }
            let patch = StillPatch::of(&project, clip);
            if video.patch != patch {
                video.worker.set_still(patch.clone());
                video.patch = patch;
                // A paused picture is decoded again with the new region.
                video.requested = None;
            }
            let map = request.map;
            // Clips about to start show the picture they start playing with.
            let st = if visible {
                map.at(t)
            } else {
                start_of_play(&map, rate, span.0, span, None).0
            };
            // Stills decode their one frame like paused clips.
            let plays = playing && visible && map.factor() > 0.0;
            if plays {
                if !video.playing {
                    video.play(map.clone(), rate, t, span);
                }
            } else if video.requested != Some(st) {
                if video.playing {
                    video.worker.pause();
                    video.playing = false;
                }
                video.generation += 1;
                video.next = None;
                video.worker.seek(st, video.generation);
                video.requested = Some(st);
            }
            // Take every frame that is due.
            loop {
                if video.next.is_none() {
                    video.next = video.worker.try_recv();
                    // Stale frames asked for a repaint too.
                    delivered |= video.next.is_some();
                }
                let Some(queued) = video.next.as_ref() else {
                    break;
                };
                if queued.generation != video.generation {
                    video.next = None;
                    continue;
                }
                if !(queued.exact || queued.due <= st) {
                    break;
                }
                let queued = video.next.take().expect("checked above");
                video.current_pts = queued.frame.pts;
                video.current_generation = queued.generation;
                video.current = Some(ImageData {
                    key: id.0,
                    // Clip ids (the keys) restart in every project.
                    serial: ImageData::next_serial(),
                    width: queued.frame.width,
                    height: queued.frame.height,
                    rgba: Arc::new(queued.frame.rgba),
                });
            }
            if plays && video.lags(st, rate) {
                // Fell behind (e.g. stalled): continue at the playhead.
                video.play(map, rate, t, span);
            }
            if let Some(err) = video.worker.take_error() {
                log::warn!("clip {id:?}: {err}");
            }
            if let Some(reason) = video.worker.take_proxy_failure()
                && let Some(source) = &video.proxy
            {
                failures.push((source.clone(), reason));
            }
        }
        for (source, reason) in failures {
            self.preview.failed(source, reason);
        }
        self.reconcile_preview_sources();
        self.settling = if delivered {
            SETTLE_UPDATES
        } else {
            self.settling.saturating_sub(1)
        };
        t
    }

    /// Whether a decoder delivered a frame within the last [`SETTLE_UPDATES`] updates:
    /// the repaints those deliveries asked for may still be running. Tests waiting for
    /// an idle UI wait for this besides [`Self::frames_ready`].
    pub fn is_settling(&self) -> bool {
        self.settling > 0
    }

    /// Current picture of a clip (for the compositor).
    pub fn frame(&self, clip: ClipId) -> Option<ImageData> {
        self.videos.get(&clip).and_then(|v| v.current.clone())
    }

    /// Media time (timestamp) of the frame a clip's current picture shows.
    pub fn frame_time(&self, clip: ClipId) -> Option<Time> {
        self.videos
            .get(&clip)
            .filter(|v| v.current.is_some())
            .map(|v| v.current_pts)
    }

    /// True when every visible media clip has a frame for the current position
    /// (used by tests and to avoid flashing incomplete composites): while paused, the
    /// frame of the last request.
    pub fn frames_ready(&self) -> bool {
        let t = self.position();
        crate::nested::frames(&self.project, t)
            .iter()
            .all(|request| {
                self.videos.get(&request.id).is_some_and(|v| {
                    v.current.is_some()
                        && v.next.is_none()
                        && v.requested.is_some()
                        && (v.playing || v.current_generation == v.generation)
                })
            })
    }
}

impl Drop for TimelinePlayer {
    fn drop(&mut self) {
        // Every decoder closes at once; then wait until all have.
        for (_, video) in self.videos.drain() {
            self.closing.add(video.worker);
        }
        if let Some(mixer) = &self.mixer {
            let _ = mixer.send(MixerCmd::Quit);
        }
        self.closing.0.clear();
        if let Some(thread) = self.mixer_thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::Speed;

    #[test]
    fn paced_play_starts_with_the_picture_export_shows_at_the_playhead() {
        let rate = FrameRate::FPS_30;
        let ms = Time::from_millis;
        let map = SourceMap {
            parents: Vec::new(),
            start: rate.time_of_frame(15),
            source_in: Time::from_seconds(1.0),
            speed: Speed::from_factor(2.0),
            min: Time::ZERO,
            max: Time::from_seconds(10.0),
            image: false,
        };
        let span = (map.start, rate.time_of_frame(40));
        // The clock has moved on a little by the time playing starts.
        let soon_after = |k| rate.time_of_frame(k) + ms(1);
        let start = |map, t, span, paused| {
            let (st, pace): (Time, Option<Pace>) = start_of_play(map, rate, t, span, paused);
            (st, pace.expect("paced").first)
        };
        let on = |k| map.at(rate.time_of_frame(k));
        // Entering the clip on its first frame, seeking to a frame or resuming on one:
        // that frame's picture, then the next frames at their times.
        assert_eq!(
            start(&map, soon_after(15), span, Some(on(15))),
            (on(15), 16)
        );
        assert_eq!(start(&map, soon_after(20), span, None), (on(20), 21));
        assert_eq!(
            start(&map, soon_after(18), span, Some(on(18))),
            (on(18), 19)
        );
        // Paused between two frames: that picture stays until the next one is due.
        let between = rate.time_of_frame(18) + ms(20);
        let paused = map.at(between);
        assert_eq!(
            start(&map, between + ms(1), span, Some(paused)),
            (paused, 19)
        );
        // A picture from before the playhead (playing on after a pause) or after it
        // (stale) does not change where playing starts.
        assert_eq!(start(&map, between, span, Some(on(17))), (on(18), 19));
        assert_eq!(start(&map, between, span, Some(on(19))), (on(18), 19));
        // A clip starting between two frames starts with the picture of its first one,
        // and from that frame on with the frame at the playhead.
        let late = SourceMap {
            start: map.start + ms(7),
            ..map.clone()
        };
        let span = (late.start, span.1);
        let first = late.at(rate.time_of_frame(16));
        assert_eq!(
            start(&late, late.start + ms(1), span, Some(first)),
            (first, 17)
        );
        assert_eq!(
            start(&late, soon_after(17), span, None),
            (late.at(rate.time_of_frame(17)), 18)
        );
        // Drawn at no project frame: the picture at the playhead.
        let span = (late.start, late.start + ms(10));
        assert_eq!(
            start(&late, late.start + ms(1), span, None).0,
            late.at(late.start + ms(1))
        );
        // Clips at normal speed or slower play every media frame from the playhead.
        let normal = SourceMap {
            speed: Speed::NORMAL,
            ..map.clone()
        };
        assert_eq!(
            start_of_play(&normal, rate, between, span, Some(paused)),
            (normal.at(between), None)
        );
    }

    #[test]
    fn clips_leaving_the_picture_do_not_wait_for_their_decoder_to_close() {
        // Closing a decoder and its threads can take a while. Meanwhile the other clips
        // play on: neither updating nor replacing the project waits for it. A later
        // update lets go of the closed workers; dropping the player waits for all.
        use std::sync::atomic::{AtomicBool, Ordering};
        const CLOSING: Duration = Duration::from_millis(400);
        let source = ClipSource::Media {
            media: ct_model::MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        };
        // A clip the project does not have, whose decoder closes once `release` says so
        // (or after a long while, so that a player waiting for it fails instead of
        // hanging), taking `closing` then.
        let gone = |player: &mut TimelinePlayer, release, closing| {
            let closed = Arc::new(AtomicBool::new(false));
            let worker = VideoWorker::closing_slowly(release, closing, closed.clone());
            let video = ClipVideo::new(worker, source.clone(), "gone.mp4".into());
            player.videos.insert(ClipId(7), video);
            closed
        };
        let mut player = TimelinePlayer::new(Arc::new(Project::default()), None, || {});
        let mut closed = Vec::new();
        let mut releases = Vec::new();
        for leave in [
            TimelinePlayer::update as fn(&mut TimelinePlayer) -> Time,
            |player| {
                player.set_project(Arc::new(Project::default()));
                Time::ZERO
            },
            |player| {
                player.reload_sources(Arc::new(Project::default()));
                Time::ZERO
            },
        ] {
            let (release, released) = crossbeam_channel::bounded(1);
            let decoder = gone(&mut player, released, CLOSING);
            leave(&mut player);
            assert!(player.videos.is_empty());
            // The decoder cannot have closed yet, however long this took.
            assert!(
                !decoder.load(Ordering::SeqCst),
                "waited for the decoder to close"
            );
            closed.push(decoder);
            releases.push(release);
        }
        drop(releases);
        drop(player);
        assert!(
            closed.iter().all(|closed| closed.load(Ordering::SeqCst)),
            "dropping the player waits until every decoder closed"
        );

        let mut player = TimelinePlayer::new(Arc::new(Project::default()), None, || {});
        let (_, released) = crossbeam_channel::bounded(1);
        let closed = gone(&mut player, released, Duration::ZERO);
        let started = Instant::now();
        player.update();
        while !(player.closing.0.is_empty() && closed.load(Ordering::SeqCst)) {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "a closed worker was kept"
            );
            std::thread::sleep(Duration::from_millis(1));
            player.update();
        }
    }

    #[test]
    fn workers_are_behind_when_their_picture_lags_and_nothing_is_waiting() {
        let ms = Time::from_millis;
        let played = RESYNC_EVERY;
        // 2× at 30 fps: steps of 67 ms; the lag allowed is 500 ms.
        let step = Speed::from_factor(2.0).source_len(FrameRate::FPS_30.frame_duration());
        assert!(!behind(ms(500), step, false, played));
        assert!(behind(ms(501), step, false, played));
        // A frame on its way, or a start just now: wait.
        assert!(!behind(ms(2_000), step, true, played));
        assert!(!behind(ms(2_000), step, false, played / 2));
        // 10×: steps of 333 ms; four of them may pass.
        let step = Speed::MAX.source_len(FrameRate::FPS_30.frame_duration());
        assert!(!behind(ms(1_333), step, false, played));
        assert!(behind(ms(1_334), step, false, played));
    }
}
