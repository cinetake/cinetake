//! Approved-current-project authority and bounded retry receipts. UI-thread only.
use std::collections::VecDeque;

use crate::{EditorApp, actions::Action, scoped_editor::EditorOwner};
use egui::Context;

use super::{edits, protocol::*};

#[path = "session/inspection_budget.rs"]
mod inspection_budget;

#[path = "session/annotation_text.rs"]
mod annotation_text;

#[path = "session/captions.rs"]
mod captions;

#[path = "session/tracks.rs"]
mod tracks;

#[path = "session/track_ducking.rs"]
mod track_ducking;

#[path = "session/training.rs"]
mod training;

#[path = "session/media_catalogue.rs"]
mod media_catalogue;

#[path = "session/media_streams.rs"]
mod media_streams;

#[path = "session/focus_root.rs"]
mod focus_root;

#[path = "session/focus_group.rs"]
mod focus_group;

#[path = "session/color_effect_review.rs"]
mod color_effect_review;
#[path = "session/cursor_image_media.rs"]
mod cursor_image_media;
#[path = "session/lut_from_grant.rs"]
mod lut_from_grant;
#[path = "session/media_matte.rs"]
mod media_matte;
#[path = "session/media_place.rs"]
mod media_place;
#[path = "session/watermark_media.rs"]
mod watermark_media;

#[path = "session/media_binding.rs"]
mod media_binding;

#[path = "session/audio_choice.rs"]
mod audio_choice;

#[path = "session/source_clock.rs"]
mod source_clock;

#[path = "session/clip_color_params.rs"]
mod clip_color_params;

#[path = "session/clip_gain.rs"]
mod clip_gain;

#[path = "session/clip_opacity.rs"]
mod clip_opacity;

#[path = "session/artwork_shapes.rs"]
mod artwork_shapes;
#[path = "session/behavior_pages.rs"]
mod behavior_pages;
#[path = "session/clip_behaviors.rs"]
mod clip_behaviors;
#[path = "session/clip_pose.rs"]
mod clip_pose;
#[path = "session/cursor_replacement.rs"]
mod cursor_replacement;
#[path = "session/motion_points_page.rs"]
mod motion_points_page;
#[path = "session/progress_keys.rs"]
mod progress_keys;
#[path = "session/svg_gradient_colors.rs"]
mod svg_gradient_colors;

#[path = "session/clip_fades.rs"]
mod clip_fades;

#[path = "session/clip_corner_pin.rs"]
mod clip_corner_pin;
#[path = "session/clip_crop.rs"]
mod clip_crop;

#[path = "session/clip_pitch.rs"]
mod clip_pitch;

#[path = "session/clip_limiter.rs"]
mod clip_limiter;

#[path = "session/clip_color_adjust.rs"]
mod clip_color_adjust;

#[path = "session/clip_chroma_key.rs"]
mod clip_chroma_key;
#[path = "session/clip_picture_frame.rs"]
mod clip_picture_frame;

#[path = "session/clip_shadow_glow.rs"]
mod clip_shadow_glow;

#[path = "session/clip_device_frame.rs"]
mod clip_device_frame;

#[path = "session/clip_mask.rs"]
mod clip_mask;

#[path = "session/annotation_region.rs"]
mod annotation_region;

#[path = "session/annotation_audio.rs"]
mod annotation_audio;

#[path = "session/annotation_shadow.rs"]
mod annotation_shadow;
#[path = "session/annotation_sketch.rs"]
mod annotation_sketch;
#[path = "session/annotation_text_outline.rs"]
mod annotation_text_outline;

#[path = "session/annotation_geometry.rs"]
mod annotation_geometry;
#[path = "session/annotation_line_ends.rs"]
mod annotation_line_ends;

#[path = "session/annotation_paint.rs"]
mod annotation_paint;
#[path = "session/annotation_style.rs"]
mod annotation_style;

#[path = "session/clip_lut.rs"]
mod clip_lut;

#[path = "session/clip_freeze_region.rs"]
mod clip_freeze_region;
#[path = "session/clip_motion_blur.rs"]
mod clip_motion_blur;
#[path = "session/clip_motion_path.rs"]
mod clip_motion_path;

#[path = "session/clip_compressor.rs"]
mod clip_compressor;

#[path = "session/clip_noise_removal.rs"]
mod clip_noise_removal;

#[path = "session/clip_levels.rs"]
mod clip_levels;

#[path = "session/clip_transitions.rs"]
mod clip_transitions;

#[path = "session/clip_layout.rs"]
mod clip_layout;

#[path = "session/clip_group.rs"]
mod clip_group;

#[path = "session/sync_identity.rs"]
mod sync_identity;

#[path = "session/corner_keys_page.rs"]
mod corner_keys_page;

#[path = "session/clip_keys.rs"]
mod clip_keys;
#[path = "session/clip_markers.rs"]
mod clip_markers;
#[path = "session/select_caption.rs"]
mod select_caption;
#[path = "session/select_clips.rs"]
mod select_clips;

#[path = "session/seek.rs"]
mod seek;
#[path = "session/set_range.rs"]
mod set_range;
#[path = "session/timeline_end.rs"]
pub(super) mod timeline_end;
#[path = "session/view.rs"]
mod view;

#[path = "session/selection.rs"]
mod selection;

struct Record {
    sequence: u64,
    request: Vec<u8>,
    reply: Reply,
    bytes: usize,
}

pub struct Session {
    token: String,
    instance: u64,
    owner: EditorOwner,
    revoked: bool,
    high_water: u64,
    records: VecDeque<Record>,
    retained_bytes: usize,
    pub(super) files: super::files::Services,
    pub(super) inputs: super::inputs::Inputs,
    color_effect_review: Option<crate::custom_color::ReviewHandle>,
    #[cfg(windows)]
    pub(super) recording: super::recording::Access,
}

impl Session {
    /// Call only after explicit UI approval and authenticated connection setup.
    /// `document_token` is an opaque observation handle, not the transport secret.
    pub fn new(app: &EditorApp, document_token: String) -> Result<Self, Failure> {
        if !(16..=128).contains(&document_token.len())
            || !document_token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(Failure::new(Code::InvalidRequest, "invalid document token"));
        }
        Ok(Self {
            token: document_token,
            instance: app.doc.instance_id(),
            owner: app.doc.editor.owner(),
            revoked: false,
            high_water: 0,
            records: VecDeque::new(),
            retained_bytes: 0,
            files: Default::default(),
            inputs: Default::default(),
            color_effect_review: None,
            #[cfg(windows)]
            recording: Default::default(),
        })
    }

    pub fn revoke(&mut self) {
        self.revoked = true;
        self.files.revoke();
        self.inputs.revoke();
        #[cfg(windows)]
        self.recording.revoke();
        self.records.clear();
        self.retained_bytes = 0;
    }

    pub fn is_revoked(&self) -> bool {
        self.revoked
    }

    /// Call at outer frame/document-change boundaries even with no queued request,
    /// so an observed replacement cannot silently restore a former approval.
    pub fn observe(&mut self, app: &EditorApp) -> bool {
        self.approved(app).is_ok()
    }

    pub fn document_ref(&self, app: &EditorApp) -> DocumentRef {
        DocumentRef {
            token: self.token.clone(),
            instance: U64(app.doc.instance_id()),
            epoch: U64(app.doc.editor.identity_epoch()),
            revision: U64(app.doc.editor.revision()),
            focus: app.doc.editor.path().iter().map(|id| U64(id.0)).collect(),
        }
    }

    fn approved(&mut self, app: &EditorApp) -> Result<(), Failure> {
        if self.revoked {
            return Err(Failure::new(
                Code::Revoked,
                "the approved session has been revoked",
            ));
        }
        if self.instance != app.doc.instance_id() || self.owner != app.doc.editor.owner() {
            self.revoke();
            return Err(Failure::new(
                Code::WrongDocument,
                "the shared editor was replaced; a new approval is required",
            ));
        }
        Ok(())
    }

    fn fresh(&self, app: &EditorApp, supplied: Option<&DocumentRef>) -> Result<(), Failure> {
        let supplied = supplied.ok_or_else(|| {
            Failure::new(
                Code::StaleDocument,
                "a current document reference is required",
            )
        })?;
        if *supplied != self.document_ref(app) {
            return Err(Failure::new(
                Code::StaleDocument,
                "document revision, epoch or focus changed",
            ));
        }
        Ok(())
    }

    /// Accepts exactly the next sequence. Replays return their existing receipt
    /// before freshness checks; evicted sequences can never become new work.
    pub fn dispatch(&mut self, app: &mut EditorApp, ctx: &Context, request: Request) -> Reply {
        let sequence = request.sequence;
        let error = |failure| Reply {
            sequence,
            result: Err(failure),
        };
        if let Err(failure) = self.approved(app) {
            return error(failure);
        }
        let bytes = match serde_json::to_vec(&request) {
            Ok(bytes) if bytes.len() <= MAX_MESSAGE_BYTES => bytes,
            _ => {
                return error(Failure::new(
                    Code::ResourceLimit,
                    "request exceeds the message bound",
                ));
            }
        };
        if sequence.0 <= self.high_water {
            return match self.records.iter().find(|r| r.sequence == sequence.0) {
                Some(record) if record.request == bytes => record.reply.clone(),
                Some(_) => error(Failure::new(
                    Code::RetryConflict,
                    "sequence already used with a different request",
                )),
                None => error(Failure::new(
                    Code::RetryExpired,
                    "the old receipt expired; the request will not be executed again",
                )),
            };
        }
        if self.high_water.checked_add(1) != Some(sequence.0) {
            return error(Failure::new(
                Code::SequenceGap,
                "request sequence must increase by exactly one",
            ));
        }
        // Reserve the maximum reply before any mutation. These are serialized
        // payload bounds, not an allocator/RSS bound or durable exactly-once log.
        let reserve = bytes.len() + MAX_REPLY_BYTES;
        while self.records.len() >= MAX_LEDGER_RECORDS
            || self.retained_bytes + reserve > MAX_LEDGER_BYTES
        {
            let Some(old) = self.records.pop_front() else {
                return error(Failure::new(
                    Code::ResourceLimit,
                    "retry storage cannot admit this request",
                ));
            };
            self.retained_bytes -= old.bytes;
        }
        let result = request
            .validate()
            .and_then(|()| self.execute(app, ctx, &request));
        let mut reply = Reply { sequence, result };
        let reply_bytes = match encode_reply(&reply) {
            Ok(encoded) => encoded.len(),
            Err(_) => {
                // Never repeat a mutation after a response-encoding failure.
                reply.result = Err(Failure::new(
                    Code::Internal,
                    "result encoding failed; inspect the project before new work",
                ));
                serde_json::to_vec(&reply).map_or(MAX_REPLY_BYTES, |b| b.len())
            }
        };
        self.high_water = sequence.0;
        let retained = bytes.len() + reply_bytes;
        self.retained_bytes += retained;
        self.records.push_back(Record {
            sequence: sequence.0,
            request: bytes,
            reply: reply.clone(),
            bytes: retained,
        });
        reply
    }

    fn execute(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        request: &Request,
    ) -> Result<Outcome, Failure> {
        match &request.command {
            Command::Grants {} => {
                let mut grants = self.files.grants();
                if let Outcome::Grants {
                    project,
                    media,
                    recording,
                    lut,
                    color_effect,
                    ..
                } = &mut grants
                {
                    *project = self.inputs.project.as_ref().map(|g| U64(g.id));
                    *media = self.inputs.media.as_ref().map(|g| U64(g.id));
                    *lut = self
                        .inputs
                        .lut
                        .grant
                        .as_ref()
                        .filter(|grant| grant.stamp.matches(app))
                        .map(|grant| U64(grant.id));
                    *color_effect = self
                        .inputs
                        .effect_review
                        .grant()
                        .filter(|id| self.inputs.effect_review.current(app, *id).is_ok())
                        .map(U64);
                    #[cfg(windows)]
                    {
                        *recording = self.recording.grant();
                    }
                    #[cfg(not(windows))]
                    let _ = recording;
                }
                Ok(grants)
            }
            #[cfg(windows)]
            Command::RecordStart { grant } => {
                self.fresh(app, request.document.as_ref())?;
                if self.files.busy() || self.inputs.busy() {
                    return Err(Failure::new(
                        Code::Busy,
                        "finish the active automation job first",
                    ));
                }
                self.recording.start(app, ctx, grant.0, self.files.id()?)
            }
            #[cfg(windows)]
            Command::RecordSetPaused { recording, paused } => {
                self.recording.pause(app, ctx, recording.0, *paused)
            }
            #[cfg(windows)]
            Command::RecordStop { recording } => self.recording.stop(app, ctx, recording.0),
            #[cfg(windows)]
            Command::RecordStatus { recording } => self.recording.status(recording.0),
            #[cfg(not(windows))]
            Command::RecordStart { .. }
            | Command::RecordSetPaused { .. }
            | Command::RecordStop { .. }
            | Command::RecordStatus { .. } => Err(Failure::new(
                Code::InvalidRequest,
                "approved recording requires Windows",
            )),
            Command::ProjectOpen { grant } | Command::MediaImport { grant } => {
                self.fresh(app, request.document.as_ref())?;
                automation_mutation_ready(app)?;
                if self.files.busy() || self.inputs.busy() || ctx.egui_wants_keyboard_input() {
                    return Err(Failure::new(
                        Code::Busy,
                        "finish the active operation first",
                    ));
                }
                if matches!(request.command, Command::ProjectOpen { .. }) {
                    self.inputs.open(app, grant.0)
                } else {
                    let id = self.files.id()?;
                    self.inputs.start_import(app, grant.0, id)
                }
            }
            Command::SaveAs { .. }
            | Command::ExportStart { .. }
            | Command::JobCancel { .. }
            | Command::JobStatus { .. } => {
                self.fresh(app, request.document.as_ref())?;
                if let Command::JobStatus { job } | Command::JobCancel { job } = request.command
                    && self.inputs.owns_job(job.0)
                {
                    if matches!(request.command, Command::JobCancel { .. }) {
                        self.inputs.cancel();
                    }
                    return self.inputs.status(job.0);
                }
                if self.inputs.busy()
                    && matches!(
                        request.command,
                        Command::SaveAs { .. } | Command::ExportStart { .. }
                    )
                {
                    return Err(Failure::new(Code::Busy, "an import is still retiring"));
                }
                let outcome = self.files.execute(app, ctx, &request.command)?;
                Ok(outcome.unwrap_or_else(|| Outcome::Saved {
                    document: self.document_ref(app),
                }))
            }
            Command::Capabilities {} => Ok(Outcome::Capabilities(Capabilities::default())),
            Command::Inspect {
                clip_offset,
                marker_offset,
                limit,
            } => {
                if request.document.is_some() {
                    self.fresh(app, request.document.as_ref())?;
                }
                let page = self.inspect(app, clip_offset.0, marker_offset.0, *limit);
                Ok(Outcome::Inspection(inspection_budget::fit(
                    page,
                    request.sequence,
                    clip_offset.0,
                    marker_offset.0,
                )?))
            }
            Command::InspectClipMarkers {
                clip,
                offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                self.inspect_clip_markers(app, *clip, offset.0, *limit)
            }
            Command::InspectClipCornerKeys {
                clip,
                corner_index,
                offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                self.inspect_clip_corner_keys(app, *clip, *corner_index, offset.0, *limit)
            }
            Command::InspectClipKeys {
                clip,
                animation_channel,
                offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                self.inspect_clip_keys(app, *clip, *animation_channel, offset.0, *limit)
            }
            Command::InspectClipBehaviors {
                clip,
                offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                self.inspect_clip_behaviors(app, *clip, offset.0, *limit)
            }
            Command::InspectClipProgressKeys {
                clip,
                target,
                offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                self.inspect_clip_progress_keys(app, *clip, *target, offset.0, *limit)
            }
            Command::InspectClipMotionPoints {
                clip,
                offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                self.inspect_clip_motion_points(app, *clip, offset.0, *limit)
            }
            Command::InspectArtworkShapes {
                clip,
                layer_index,
                offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                self.inspect_artwork_shapes(app, *clip, *layer_index, offset.0, *limit)
            }
            Command::InspectSvgGradientStops {
                clip,
                shape_index,
                stroke,
                offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                self.inspect_svg_gradient_stops(app, *clip, *shape_index, *stroke, offset.0, *limit)
            }
            Command::InspectTracks { offset, limit } => {
                self.fresh(app, request.document.as_ref())?;
                Ok(Outcome::TracksInfo {
                    inspection: self.inspect_tracks(app, offset.0, *limit),
                })
            }
            Command::InspectTraining {
                question_offset,
                hotspot_offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                Ok(Outcome::TrainingInspection(self.inspect_training(
                    app,
                    question_offset.0,
                    hotspot_offset.0,
                    *limit,
                )))
            }
            Command::InspectMedia { offset, limit } => {
                self.fresh(app, request.document.as_ref())?;
                Ok(Outcome::MediaInspection {
                    inspection: self.inspect_media(app, offset.0, *limit),
                })
            }
            Command::InspectMediaStreams {
                media,
                offset,
                limit,
            } => {
                self.fresh(app, request.document.as_ref())?;
                Ok(Outcome::MediaStreamsInfo {
                    inspection: self.inspect_media_streams(app, *media, offset.0, *limit)?,
                })
            }
            Command::ChooseAudioStream { clip, audio_stream } => {
                self.fresh(app, request.document.as_ref())?;
                automation_mutation_ready(app)?;
                if self.files.busy() || self.inputs.busy() || ctx.egui_wants_keyboard_input() {
                    return Err(Failure::new(
                        Code::Busy,
                        "finish the active operation first",
                    ));
                }
                self.choose_audio_stream(app, ctx, *clip, *audio_stream)
            }
            Command::FocusRoot {} => self.focus_root(app, ctx, request.document.as_ref()),
            Command::FocusGroup { clip } => {
                self.focus_group(app, ctx, request.document.as_ref(), *clip)
            }
            Command::WatermarkFromMedia { media } => {
                self.watermark_from_media(app, ctx, request.document.as_ref(), *media)
            }
            Command::MatteFromMedia {
                clip,
                media,
                matte_mode,
            } => self.matte_from_media(
                app,
                ctx,
                request.document.as_ref(),
                *clip,
                *media,
                *matte_mode,
            ),
            Command::ReviewColorEffectFromGrant { clip, grant } => self
                .review_color_effect_from_grant(app, ctx, request.document.as_ref(), *clip, *grant),
            Command::LutFromGrant { clip, grant } => {
                self.lut_from_grant(app, ctx, request.document.as_ref(), *clip, *grant)
            }
            Command::CursorImageFromMedia { clip, media } => {
                self.cursor_image_from_media(app, ctx, request.document.as_ref(), *clip, *media)
            }
            Command::PlaceMedia { media, track, at } => self.place_media(
                app,
                ctx,
                request.document.as_ref(),
                media_place::Placement {
                    media: *media,
                    track: *track,
                    at: *at,
                    audio_stream: None,
                    scope: media_place::Scope::Root,
                },
            ),
            Command::PlaceMediaWithAudio {
                media,
                track,
                at,
                audio_stream,
            } => self.place_media(
                app,
                ctx,
                request.document.as_ref(),
                media_place::Placement {
                    media: *media,
                    track: *track,
                    at: *at,
                    audio_stream: Some(*audio_stream),
                    scope: media_place::Scope::Root,
                },
            ),
            Command::PlaceMediaInFocus {
                media,
                track,
                at,
                audio,
            } => self.place_media(
                app,
                ctx,
                request.document.as_ref(),
                media_place::Placement {
                    media: *media,
                    track: *track,
                    at: *at,
                    audio_stream: match audio {
                        PlacementAudio::First {} => None,
                        PlacementAudio::Global { index } => Some(*index),
                    },
                    scope: media_place::Scope::Focused,
                },
            ),
            Command::Seek { time } => self.seek(app, ctx, request.document.as_ref(), time.0),
            Command::SetRange { start, end } => {
                self.set_range(app, ctx, request.document.as_ref(), start.0, end.0)
            }
            Command::ClearRange {} => self.clear_range(app, ctx, request.document.as_ref()),
            Command::SelectCaption { caption } => {
                self.select_caption(app, ctx, request.document.as_ref(), *caption)
            }
            Command::SelectClips { clips } => {
                self.select_clips(app, ctx, request.document.as_ref(), clips)
            }
            Command::EditBatch { operations } => {
                self.fresh(app, request.document.as_ref())?;
                if self.files.busy() || self.inputs.busy() {
                    return Err(Failure::new(
                        Code::Busy,
                        "an owned export is still retiring",
                    ));
                }
                automation_mutation_ready(app)?;
                if ctx.egui_wants_keyboard_input() {
                    return Err(Failure::new(
                        Code::Busy,
                        "a UI text control owns keyboard input",
                    ));
                }
                let applied = edits::apply(app, operations, &ct_i18n::tr("automation-edit"))?;
                if applied.changed {
                    notify_changed(app);
                    ctx.request_repaint();
                }
                Ok(Outcome::Edited {
                    document: self.document_ref(app),
                    changed: applied.changed,
                    operations: applied.operations,
                })
            }
            Command::InspectCaptions { offset, limit } => {
                self.fresh(app, request.document.as_ref())?;
                automation_mutation_ready(app)?;
                if self.files.busy() || self.inputs.busy() || ctx.egui_wants_keyboard_input() {
                    return Err(Failure::new(
                        Code::Busy,
                        "finish the active operation first",
                    ));
                }
                Ok(Outcome::CaptionInspection(
                    self.inspect_captions(app, offset.0, *limit),
                ))
            }
            Command::Undo {} | Command::Redo {} => {
                self.fresh(app, request.document.as_ref())?;
                if self.files.busy() || self.inputs.busy() {
                    return Err(Failure::new(
                        Code::Busy,
                        "an owned export is still retiring",
                    ));
                }
                automation_mutation_ready(app)?;
                if ctx.egui_wants_keyboard_input() {
                    return Err(Failure::new(
                        Code::Busy,
                        "a UI text control owns keyboard input",
                    ));
                }
                let (action, available) = if request.command == (Command::Undo {}) {
                    (Action::Undo, app.doc.editor.can_undo())
                } else {
                    (Action::Redo, app.doc.editor.can_redo())
                };
                if available && !app.is_enabled(action) {
                    return Err(Failure::new(
                        Code::Busy,
                        "the UI cannot execute this history command now",
                    ));
                }
                let before = app.doc.editor.revision();
                if available {
                    app.execute(ctx, action);
                }
                let changed = app.doc.editor.revision() != before;
                if changed {
                    notify_changed(app);
                    ctx.request_repaint();
                }
                Ok(Outcome::History {
                    document: self.document_ref(app),
                    changed,
                    can_undo: app.doc.editor.can_undo(),
                    can_redo: app.doc.editor.can_redo(),
                })
            }
        }
    }

    fn inspect(
        &self,
        app: &EditorApp,
        clip_offset: u64,
        marker_offset: u64,
        limit: u32,
    ) -> Inspection {
        let rate = app.frame_rate();
        let project = app.project();
        let timeline = &project.timeline;
        let clip_count = timeline
            .tracks
            .iter()
            .map(|t| t.clips.len() as u64)
            .sum::<u64>();
        let marker_count = timeline.markers.len() as u64;
        let clips = timeline
            .tracks
            .iter()
            .enumerate()
            .flat_map(|(ti, track)| track.clips.iter().map(move |clip| (ti, track, clip)))
            .enumerate()
            .filter(|(index, _)| (*index as u64) >= clip_offset)
            .take(limit as usize)
            .map(|(_, (ti, track, clip))| {
                let (name, name_truncated) = match &clip.name {
                    Some(name) => {
                        let (name, cut) = bounded_text(name);
                        (Some(name), cut)
                    }
                    None => (None, false),
                };
                ClipInfo {
                    id: U64(clip.id.0),
                    track: U64(track.id.0),
                    track_index: U64(ti as u64),
                    locked: track.locked,
                    name,
                    name_truncated,
                    start: I64(clip.start.ticks()),
                    duration: I64(clip.duration.ticks()),
                    media_binding: Some(media_binding::inspect(&clip.source)),
                    source_clock: Some(source_clock::inspect(clip)),
                    audio_gain: Some(clip_gain::inspect(clip)),
                    audio_gain_keys: Some(ClipGainKeys::from_saved(&clip.audio.volume)),
                    opacity: Some(clip_opacity::inspect(clip)),
                    opacity_keys: Some(ClipOpacityKeys::from_saved(&clip.transform.opacity)),
                    position_keys: Some(ClipPositionKeys::from_saved(&clip.transform.position)),
                    scale_keys: Some(ClipScaleKeys::from_saved(&clip.transform.scale)),
                    rotation_keys: Some(ClipRotationKeys::from_saved(&clip.transform.rotation)),
                    pose: Some(clip_pose::inspect(clip)),
                    behaviors: Some(clip_behaviors::inspect(clip)),
                    cursor_controls: Some(ClipCursorControls::from_saved(&clip.cursor)),
                    cursor_replacement: Some(cursor_replacement::inspect(clip)),
                    cursor_decorations: Some(ClipCursorDecorations::from_saved(&clip.cursor)),
                    cursor_magnify: Some(ClipCursorMagnify::from_saved(&clip.cursor)),
                    cursor_click_feedback: Some(ClipCursorClickFeedback::from_saved(&clip.cursor)),
                    crop: Some(clip_crop::inspect(clip)),
                    crop_keys: Some(ClipCropKeys::from_saved(&clip.transform.crop)),
                    corner_pin: Some(clip_corner_pin::inspect(clip)),
                    audio_fades: Some(clip_fades::inspect(clip)),
                    audio_pitch: Some(clip_pitch::inspect(clip)),
                    audio_limiter: Some(clip_limiter::inspect(clip)),
                    color_adjust: Some(clip_color_adjust::inspect(clip)),
                    chroma_key: Some(clip_chroma_key::inspect(clip)),
                    picture_frame: Some(clip_picture_frame::inspect(clip)),
                    shadow_glow: Some(clip_shadow_glow::inspect(clip)),
                    device_frame: Some(clip_device_frame::inspect(clip)),
                    background_palette: Some(match &clip.source {
                        ct_model::ClipSource::Background(background) => {
                            ClipBackgroundPalette::Saved {
                                kind: background.kind,
                                colors: background.colors,
                            }
                        }
                        _ => ClipBackgroundPalette::None {},
                    }),
                    background_motion: Some(ClipBackgroundMotion::from_saved(&clip.source)),
                    mask: Some(clip_mask::inspect(clip)),
                    matte: Some(ClipMatteInfo::from_saved(clip.effects.matte)),
                    freeze_region: Some(clip_freeze_region::inspect(clip)),
                    annotation_text: Some(annotation_text::inspect(clip)),
                    annotation_paint: Some(annotation_paint::inspect(clip)),
                    annotation_geometry: Some(annotation_geometry::inspect(clip)),
                    annotation_line_ends: Some(annotation_line_ends::inspect(clip)),
                    annotation_shadow: Some(annotation_shadow::inspect(clip)),
                    annotation_region: Some(annotation_region::inspect(clip)),
                    annotation_audio: Some(annotation_audio::inspect(clip)),
                    annotation_sketch: Some(annotation_sketch::inspect(clip)),
                    annotation_text_outline: Some(annotation_text_outline::inspect(clip)),
                    motion_blur: Some(clip_motion_blur::inspect(clip)),
                    motion_path: Some(clip_motion_path::inspect(clip)),
                    lut: Some(clip_lut::inspect(clip)),
                    annotation_style: Some(annotation_style::inspect(clip)),
                    audio_compressor: Some(clip_compressor::inspect(clip)),
                    audio_noise_removal: Some(clip_noise_removal::inspect(clip)),
                    audio_levels: Some(clip_levels::inspect(clip)),
                    transitions: Some(clip_transitions::inspect(clip)),
                    keep_pitch: Some(clip.audio.keep_pitch),
                    timed_layout: Some(clip_layout::inspect(clip)),
                    group: Some(clip_group::inspect(clip)),
                    sync_identity: Some(sync_identity::inspect(clip)),
                    color_effect: Some(clip_color_params::inspect(clip)),
                }
            })
            .collect::<Vec<_>>();
        let markers = timeline
            .markers
            .iter()
            .enumerate()
            .filter(|(index, _)| (*index as u64) >= marker_offset)
            .take(limit as usize)
            .map(|(_, marker)| {
                let (label, label_truncated) = bounded_text(&marker.label);
                MarkerInfo {
                    id: U64(marker.id.0),
                    time: I64(marker.time.ticks()),
                    label,
                    label_truncated,
                }
            })
            .collect::<Vec<_>>();
        let next_clip = clip_offset.saturating_add(clips.len() as u64);
        let next_marker = marker_offset.saturating_add(markers.len() as u64);
        Inspection {
            document: self.document_ref(app),
            name: bounded_text(&app.doc.name()).0,
            dirty: app.doc.is_dirty(),
            canvas: project.settings.canvas,
            canvas_background: Some(app.root_project().settings.background),
            watermark: Some(WatermarkInfo::from_saved(
                app.root_project().settings.watermark.as_ref(),
            )),
            frame_rate: Some(FrameRateInfo {
                num: U64(u64::from(rate.num)),
                den: U64(u64::from(rate.den)),
            }),
            view: Some(view::snapshot(app)),
            timeline_end: Some(timeline_end::inspect(timeline)),
            clip_count: U64(clip_count),
            marker_count: U64(marker_count),
            clips,
            markers,
            next_clip_offset: (next_clip < clip_count).then_some(U64(next_clip)),
            next_marker_offset: (next_marker < marker_count).then_some(U64(next_marker)),
            selected_clips: app
                .state
                .selection
                .iter()
                .take(MAX_PAGE as usize)
                .map(|id| U64(id.0))
                .collect(),
            selection_truncated: app.state.selection.len() > MAX_PAGE as usize,
            selection: Some(selection::snapshot(app)),
            scope_locked: app.doc.editor.is_scope_locked(),
            busy: automation_mutation_ready(app).is_err(),
            can_undo: app.doc.editor.can_undo(),
            can_redo: app.doc.editor.can_redo(),
        }
    }
}

fn bounded_text(text: &str) -> (String, bool) {
    let mut end = text.len().min(MAX_INSPECT_TEXT_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_owned(), end != text.len())
}

/// Revoke held drafts immediately, including edit then Undo before another paint.
/// A true no-op deliberately never calls this hook.
pub(super) fn notify_changed(app: &mut EditorApp) {
    crate::transcription_review::source_changed(app);
    crate::alignment_review::source_changed(app);
    crate::timed_layout_review::selection_changed(app);
    crate::training_review::selection_changed(app);
}

/// Admission for every automation entry point: the shared UI arbitration plus
/// the human review owners a client must never override. The transport must
/// never clear these states to force a command through, and must call the
/// service on the app thread only.
pub fn automation_mutation_ready(app: &EditorApp) -> Result<(), Failure> {
    mutation_ready(app)?;
    if human_review_open(app) {
        return Err(Failure::new(
            Code::Busy,
            "finish the active UI operation before editing through automation",
        ));
    }
    Ok(())
}

/// Conservative UI arbitration shared with the human takes workspace admission.
/// It deliberately leaves human reviews to each caller: the user may decide to
/// leave their own review for a take, while automation must not. Automation
/// entry points use `automation_mutation_ready` instead.
pub fn mutation_ready(app: &EditorApp) -> Result<(), Failure> {
    if app.doc.editor.is_scope_locked() {
        return Err(Failure::new(
            Code::Locked,
            "the focused composition is locked",
        ));
    }
    if app.has_open_live_edit()
        || app.is_dragging_edit()
        || app.is_placing_narration()
        || app.is_placing_recording()
        || !app.is_enabled(Action::AddMarker)
        || app.state.pending.is_some()
        || app.state.show_preferences
        || app.state.show_about
        || app.state.palette.is_some()
        || app.state.export_dialog.is_some()
        || app.state.export_run.is_some()
        || app.state.project_theme.open
        || app.state.project_package.is_busy()
        || app.state.media_replace.is_open()
        || app.state.quick_layout.is_some()
        || app.state.batch_export.is_some()
        || app.state.caption_fade.is_some()
        || app.state.timeline.captions.typewriter_duration.is_some()
        || app.state.fullscreen_preview.is_open()
        || app.state.recorder_region.is_open()
        || app.transcription_review.is_busy()
        || crate::transcription_review::transcripts::has_uncommitted_correction(app)
        || crate::transcription_review::transcripts::transition_pending(app)
        || app.alignment_review.is_busy()
        || app.timed_layout_review.is_open()
        || app.training_review.is_open()
        || app.takes.is_reviewing()
        || app.shotlist.is_reviewing()
        || app.scene_package.is_open()
        || app.scene_package.is_busy()
    {
        return Err(Failure::new(
            Code::Busy,
            "finish the active UI operation before editing through automation",
        ));
    }
    #[cfg(windows)]
    if app.state.recorder_dialog.is_some() {
        return Err(Failure::new(Code::Busy, "recording setup is active"));
    }
    Ok(())
}

/// Human review and audition owners that view-only seek/range already refuse.
/// A model edit would make their stamped drafts stale and discard them, e.g. an
/// unapplied custom-color review, so automation mutations must never be
/// admitted past them. The human takes workspace keeps its own narrower rules.
fn human_review_open(app: &EditorApp) -> bool {
    use crate::silence_review::Phase;
    use crate::transcription_review::transcripts::{caption_append, reviewed_cut, span_review};
    app.custom_color.is_open()
        || caption_append::is_open(app)
        || reviewed_cut::panel_view(app).is_some()
        || reviewed_cut::owns_audition(app)
        || span_review::owns_audition(app)
        || app.alignment_review.owns_audition()
        || app.screenshot_tutorial.is_open()
        || app.screenshot_tutorial.busy()
        || matches!(app.silence_review.phase(), Phase::Pending | Phase::Ready)
        || matches!(
            app.silence_review.composition.phase(),
            Phase::Pending | Phase::Ready
        )
}

#[cfg(test)]
mod tests;
