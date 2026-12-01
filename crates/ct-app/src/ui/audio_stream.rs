//! Explicit clip source choice shared by Properties and caption generation.

use crate::ui::widgets::ComboBoxExt as _;
use std::sync::Arc;

use ct_i18n::tr;
use ct_model::{Clip, ClipId, ClipSource, EditError, MediaId, MediaItem, Speed, Time, TrackId};
use egui::{Button, ComboBox, Context, Id, Popup, Ui};

use crate::transcription_review::worker::SourceSnapshot;
use crate::{EditorApp, media_library::EntryStatus, scoped_editor::EditorOwner};

#[derive(Default)]
pub(crate) struct State {
    // A held request keeps this allocation alive; equal numeric history counters
    // and an observed selection away/back cannot recreate its authority.
    selection_owner: Arc<()>,
    active: Option<Active>,
}

struct Active {
    surface: &'static str,
    widget: Option<Id>,
    popup: Option<Id>,
    request: Request,
    seen: bool,
}

#[derive(Clone, PartialEq)]
struct Source {
    clip: ClipId,
    track: TrackId,
    media: MediaId,
    video: Option<usize>,
    audio: usize,
    start: Time,
    duration: Time,
    source_in: Time,
    source_len: Option<Time>,
    speed: Speed,
    keep_pitch: bool,
}

impl Source {
    fn of(clip: &Clip, track: TrackId) -> Option<Self> {
        let ClipSource::Media {
            media,
            video_stream,
            audio_stream: Some(audio),
        } = clip.source
        else {
            return None;
        };
        Some(Self {
            clip: clip.id,
            track,
            media,
            video: video_stream,
            audio,
            start: clip.start,
            duration: clip.duration,
            source_in: clip.source_in,
            source_len: clip.source_len,
            speed: clip.speed,
            keep_pitch: clip.audio.keep_pitch,
        })
    }
}

fn unique_audio(item: &MediaItem, index: usize) -> Option<&ct_model::media::AudioStreamInfo> {
    let mut matches = item
        .info
        .audio
        .iter()
        .filter(|stream| stream.index == index);
    let stream = matches.next()?;
    (matches.next().is_none() && !item.info.video.iter().any(|video| video.index == index))
        .then_some(stream)
}

fn supported(item: &MediaItem, index: usize) -> bool {
    unique_audio(item, index)
        .is_some_and(|stream| (1..=2).contains(&stream.channels) && stream.sample_rate > 0)
}

fn selected(app: &EditorApp) -> Option<(&Clip, TrackId)> {
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    let at = app.project().timeline.find(*id)?;
    let track = &app.project().timeline.tracks[at.track];
    Some((&track.clips[at.index], track.id))
}

fn eligible(app: &EditorApp) -> Option<(Source, &MediaItem, u64)> {
    if app.is_focused_scope_locked() || app.is_dragging_edit() {
        return None;
    }
    let (clip, track_id) = selected(app)?;
    let at = app.project().timeline.find(clip.id)?;
    if app.project().timeline.tracks[at.track].locked || clip.is_still() {
        return None;
    }
    let source = Source::of(clip, track_id)?;
    let item = app.project().media(source.media)?;
    unique_audio(item, source.audio)?;
    if item.info.is_still_image
        || source.video.is_some_and(|index| {
            item.info
                .video
                .iter()
                .filter(|video| video.index == index)
                .count()
                != 1
                || item.info.audio.iter().any(|audio| audio.index == index)
        })
    {
        return None;
    }
    let entry = app.media.get(source.media)?;
    if entry.status != EntryStatus::Ready
        || entry.path != item.path
        || entry.info.as_ref() != Some(&item.info)
    {
        return None;
    }
    Some((source, item, entry.generation()))
}

/// Captured only for an explicit popup/action, never a full Clip paint snapshot.
pub(crate) struct Request {
    document: u64,
    editor: EditorOwner,
    selection_owner: Arc<()>,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    source: Source,
    media: MediaItem,
    generation: u64,
    file: SourceSnapshot,
}

impl Request {
    pub(crate) fn capture(app: &EditorApp) -> Option<Self> {
        let (source, media, generation) = eligible(app)?;
        let file = SourceSnapshot::capture(&media.path).ok()?;
        Some(Self {
            document: app.doc.instance_id(),
            editor: app.doc.editor.owner(),
            selection_owner: Arc::clone(&app.audio_stream_choice.selection_owner),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.editor.path().to_vec(),
            source,
            media: media.clone(),
            generation,
            file,
        })
    }

    // No filesystem polling during paint. The explicit command checks its file
    // observation before and after ending the current live edit.
    fn current(&self, app: &EditorApp) -> bool {
        let Some((source, media, generation)) = eligible(app) else {
            return false;
        };
        self.document == app.doc.instance_id()
            && self.editor == app.doc.editor.owner()
            && Arc::ptr_eq(
                &self.selection_owner,
                &app.audio_stream_choice.selection_owner,
            )
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.path == app.doc.editor.path()
            && self.source == source
            && self.media == *media
            && self.generation == generation
    }

    pub(crate) fn execute(&self, app: &mut EditorApp, target: usize) -> bool {
        if target == self.source.audio
            || !supported(&self.media, target)
            || !self.current(app)
            || !self.file.matches(&self.media.path)
        {
            return false;
        }
        app.finish_live_edit();
        if !self.current(app) || !self.file.matches(&self.media.path) {
            return false;
        }
        let changed = app
            .edit(&tr("prop-audio-stream"), |project| {
                let item = project
                    .media(self.source.media)
                    .ok_or(EditError::NotFound)?;
                if item != &self.media || !supported(item, target) {
                    return Err(EditError::Nothing);
                }
                let at = project
                    .timeline
                    .find(self.source.clip)
                    .ok_or(EditError::NotFound)?;
                let track = &mut project.timeline.tracks[at.track];
                if track.locked {
                    return Err(EditError::Locked);
                }
                let clip = &mut track.clips[at.index];
                if Source::of(clip, track.id).as_ref() != Some(&self.source) {
                    return Err(EditError::Nothing);
                }
                let ClipSource::Media { audio_stream, .. } = &mut clip.source else {
                    return Err(EditError::Nothing);
                };
                *audio_stream = Some(target);
                Ok(())
            })
            .is_some();
        if changed {
            selection_changed(app);
            crate::transcription_review::source_changed(app);
            crate::alignment_review::source_changed(app);
            crate::timed_layout_review::selection_changed(app);
            crate::training_review::selection_changed(app);
            crate::training_review::selection_changed(app);
        }
        changed
    }
}

/// Explicit service choice uses the same current selection, source/file authority
/// and transaction as Properties. None is refusal; Some(false) is an admitted
/// current value, including a uniquely bound unsupported current layout.
pub(crate) fn choose_selected(app: &mut EditorApp, clip: ClipId, target: usize) -> Option<bool> {
    let request = Request::capture(app)?;
    if request.source.clip != clip
        || !request.current(app)
        || !request.file.matches(&request.media.path)
    {
        return None;
    }
    if target == request.source.audio {
        return Some(false);
    }
    request.execute(app, target).then_some(true)
}

/// Called at observed selection/focus transitions, including before LocalView restore.
pub(crate) fn selection_changed(app: &mut EditorApp) {
    app.audio_stream_choice.selection_owner = Arc::new(());
}

/// Read-only token for other source-bound property controls.
pub(crate) fn selection_owner(app: &EditorApp) -> Arc<()> {
    Arc::clone(&app.audio_stream_choice.selection_owner)
}

fn close(ctx: &Context, active: &Active) {
    if let Some(popup) = active.popup {
        Popup::close_id(ctx, popup);
    }
}

pub(crate) fn begin_frame(app: &mut EditorApp, ctx: &Context) {
    if let Some(mut active) = app.audio_stream_choice.active.take() {
        if !active.request.current(app)
            || !active.widget.is_some_and(|id| ComboBox::is_open(ctx, id))
        {
            close(ctx, &active);
        } else {
            active.seen = false;
            app.audio_stream_choice.active = Some(active);
        }
    }
}

pub(crate) fn end_frame(app: &mut EditorApp, ctx: &Context) {
    if let Some(active) = app.audio_stream_choice.active.take() {
        if !active.seen
            || !active.request.current(app)
            || !active.widget.is_some_and(|id| ComboBox::is_open(ctx, id))
        {
            close(ctx, &active);
        } else {
            app.audio_stream_choice.active = Some(active);
        }
    }
}

fn option_text(stream: &ct_model::media::AudioStreamInfo) -> String {
    let technical = ct_i18n::tr!(
        "prop-audio-stream-option",
        index = stream.index.to_string(),
        channels = stream.channels.to_string(),
        rate = stream.sample_rate.to_string()
    );
    match stream
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
    {
        Some(title) => format!("{title} · {technical}"),
        None => technical,
    }
}

pub(crate) fn show(ui: &mut Ui, app: &mut EditorApp, surface: &'static str) {
    let Some((clip, track)) = selected(app) else {
        return;
    };
    if clip.is_still() {
        return;
    }
    let Some(source) = Source::of(clip, track) else {
        return;
    };
    let current = app
        .project()
        .media(source.media)
        .and_then(|item| unique_audio(item, source.audio))
        .map(option_text)
        .unwrap_or_else(|| {
            ct_i18n::tr!(
                "prop-audio-stream-missing",
                index = source.audio.to_string()
            )
        });
    let enabled = eligible(app)
        .is_some_and(|(_, item, _)| item.info.audio.iter().any(|s| supported(item, s.index)));
    let salt = (
        "clip_audio_stream",
        surface,
        app.doc.instance_id(),
        app.doc.editor.path().to_vec(),
        source.clip,
    );
    let mut active = app.audio_stream_choice.active.take();
    let mut choice = None;
    let mut stale = false;
    let mut needs_cjk = false;
    ui.label(tr("prop-audio-stream"));
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            ComboBox::from_id_salt(&salt)
                .width(ui.available_width())
                .truncate()
                .selected_text(&current)
                .show_choices(ui, |ui| {
                    if active.as_ref().is_none_or(|a| a.surface != surface) {
                        if let Some(previous) = active.take() {
                            close(ui.ctx(), &previous);
                        }
                        active = Request::capture(app).map(|request| Active {
                            surface,
                            widget: None,
                            popup: None,
                            request,
                            seen: true,
                        });
                    }
                    let Some(a) = &mut active else {
                        stale = true;
                        ui.close();
                        return;
                    };
                    a.seen = true;
                    if !a.request.current(app) {
                        stale = true;
                        ui.close();
                        return;
                    }
                    for stream in &a.request.media.info.audio {
                        let text = option_text(stream);
                        let writable = supported(&a.request.media, stream.index);
                        let response = ui
                            .push_id(stream.index, |ui| {
                                ui.add_enabled(
                                    writable,
                                    Button::selectable(
                                        stream.index == a.request.source.audio,
                                        &text,
                                    )
                                    .truncate(),
                                )
                            })
                            .inner;
                        super::widgets::accessible_name(&response, &text);
                        if ui.is_rect_visible(response.rect) {
                            needs_cjk |= app.fonts.needs_cjk_for_text(&text);
                        }
                        response
                            .clone()
                            .on_hover_text(&text)
                            .on_disabled_hover_text(tr("prop-audio-stream-unsupported"));
                        if response.clicked() {
                            choice = Some(stream.index);
                            ui.close();
                        }
                    }
                })
        })
        .inner;
    super::widgets::accessible_name(&response.response, &tr("prop-audio-stream"));
    if ui.is_rect_visible(response.response.rect) {
        needs_cjk |= app.fonts.needs_cjk_for_text(&current);
    }
    response
        .response
        .clone()
        .on_hover_text(&current)
        .on_disabled_hover_text(tr("prop-audio-stream-unavailable"));
    ui.small(tr("prop-audio-stream-help"));
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    if let Some(mut a) = active {
        if a.surface == surface {
            // Keep egui's actual response identity; do not reconstruct its salt.
            a.widget = Some(response.response.id);
            a.popup = Some(Popup::default_response_id(&response.response));
            if let Some(target) = choice {
                // Execution uses the retained opening authority, not a new capture.
                let was_current_choice = target == a.request.source.audio;
                if !a.request.execute(app, target) && !was_current_choice {
                    stale = true;
                }
                close(ui.ctx(), &a);
            } else if !stale && ComboBox::is_open(ui.ctx(), response.response.id) {
                app.audio_stream_choice.active = Some(a);
            }
        } else {
            app.audio_stream_choice.active = Some(a);
        }
    }
    if stale {
        app.notify(tr("prop-audio-stream-stale"), false);
    }
}
