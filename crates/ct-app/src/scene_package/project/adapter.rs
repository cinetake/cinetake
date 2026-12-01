//! From an import plan and the editing copies of its media to the editor's project.
//!
//! No file of the package or of the copies is opened here. The plan says what an
//! import holds in the package's own terms; this module writes exactly that into the
//! editor's model and switches nothing on beside it: no ducking, no levelling, no
//! effects, no automatic captions, every clip at the canvas's own size. One thing
//! is asked of the machine: the text layout says where the last baseline of a cue
//! lies in the font the editor draws captions with, which reads the system's fonts.
//!
//! Where the model has another way of saying the same thing, the adapter uses it
//! and names it in a [`Note`] for the import report. Where the model cannot hold a
//! value of the plan exactly, the import is refused with the reason (PRF-002): what
//! cannot be shown exactly is refused, never changed in silence.

use super::{
    Issue, Report,
    import::{Captions, CutKind, MediumKind, Plan, SoundClip, linear_gain},
    manifest::{CaptionStyle as PackageStyle, PROFILE},
};
use ct_model::{
    Animatable, Easing, Keyframe, MediaInfo, MediaItem, Project, Time,
    annotation::{Rgba, Stroke, TextBlock, VAlign},
    captions::CaptionStyle,
    timeline::{Clip, ClipSource, MIN_CLIP_DURATION, Timeline},
    transition::{Transition, TransitionKind},
};
use std::path::PathBuf;

#[cfg(test)]
pub(super) mod tests;

/// The editing copy of one medium of the plan, as the editor verified it.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// The medium's id in the package.
    pub media_id: String,
    /// Shown as the medium's name in the editor.
    pub name: String,
    /// Where the copy lies while the project is built.
    pub path: PathBuf,
    pub info: MediaInfo,
    /// The length of the copy by its frames or samples, exact in ticks.
    pub duration: Time,
}

/// An imported project, and what is said about it beside the project. Every media
/// item of the project carries the provenance its medium came with.
#[derive(Clone, Debug)]
pub struct Imported {
    pub project: Project,
    /// What the adapter wrote in the editor's terms instead of the plan's, in a
    /// fixed order.
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub kind: NoteKind,
    /// The ids of the items or tracks of the package the note is about.
    pub objects: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    /// Sound fades are volume keyframes with straight segments: the editor's own
    /// clip fades follow a quarter sine, which is another shape than the linear
    /// amplitude ramp of the package.
    SoundFades,
    /// A muted sound item is a clip at volume zero: the editor mutes tracks, not
    /// clips. The gain and fades of such an item are not kept.
    MutedItems,
    /// The language of the caption track is not stored: the editor's caption track
    /// has none.
    CaptionLanguage,
    /// Captions whose last baseline the package puts lower than the editor can
    /// place a text box: what hangs below a baseline would leave the picture. They
    /// stand at the lower edge instead.
    CaptionPlacement,
}

fn refused(message: String) -> Report {
    Report::blocked(Issue::refusal(
        "PRF-002",
        "/timeline",
        format!("{PROFILE}: {message}"),
    ))
}

/// One conversion for every time the adapter derives: sums and differences of
/// package times stay inside the model's range or the import is refused.
fn ticks(value: i128, what: &str) -> Result<Time, Report> {
    i64::try_from(value).map(Time::from_ticks).map_err(|_| {
        refused(format!(
            "cannot hold the time of {what}: it leaves the editor's range"
        ))
    })
}

fn wide(time: Time) -> i128 {
    i128::from(time.ticks())
}

/// What can be decided from the plan alone, before any medium is read: everything
/// [`project`] refuses except a clip that reaches past the end of its copy.
pub fn check(plan: &Plan) -> Result<(), Report> {
    let sources: Vec<Source> = plan
        .media
        .iter()
        .map(|medium| Source {
            media_id: medium.id.clone(),
            name: medium.id.clone(),
            path: PathBuf::from(&medium.path),
            info: MediaInfo {
                duration: Time::MAX,
                container: String::new(),
                video: Vec::new(),
                audio: Vec::new(),
                file_size: 0,
                is_still_image: false,
            },
            duration: Time::MAX,
        })
        .collect();
    project(plan, &sources).map(drop)
}

/// The project the plan describes, on the given copies. Tracks are stored from the
/// lowest layer up: the sound tracks in reverse order, then the picture track, so
/// that the editor lists the picture first and the sound tracks below it in the
/// package's order.
pub fn project(plan: &Plan, sources: &[Source]) -> Result<Imported, Report> {
    let mut project = Project::default();
    project.settings.canvas = [plan.canvas.width, plan.canvas.height];
    project.settings.frame_rate = plan.canvas.frame_rate;
    project.settings.sample_rate = plan.canvas.sample_rate;
    project.settings.background = colour(plan.canvas.background)
        .ok_or_else(|| refused("cannot read the canvas background".into()))?;
    project.settings.watermark = None;

    // Every medium of the plan, in its order, with the provenance it came with:
    // what the package says, also where it says that it does not know.
    let mut media = Vec::new();
    for medium in &plan.media {
        let source = sources
            .iter()
            .find(|source| source.media_id == medium.id)
            .ok_or_else(|| refused(format!("has no editing copy of medium {}", medium.id)))?;
        let id = project.new_media_id();
        let mut info = source.info.clone();
        info.duration = source.duration;
        project.media.push(MediaItem {
            id,
            path: source.path.clone(),
            name: source.name.clone(),
            info,
            cursor: None,
            provenance: Some(medium.provenance.clone()),
        });
        media.push((medium.id.as_str(), medium.kind, id, source.duration));
    }
    let find = |media_id: &str, kind: MediumKind| {
        media
            .iter()
            .find(|(id, found, ..)| *id == media_id && *found == kind)
            .map(|(_, _, id, length)| (*id, *length))
            .ok_or_else(|| {
                refused(format!(
                    "has no medium {media_id} of the kind an item needs"
                ))
            })
    };
    // A clip plays `duration` of its copy from `source_in`; the copy must hold it.
    let placed = |item: &str, source_in: Time, duration: Time, length: Time| {
        if duration < MIN_CLIP_DURATION {
            return Err(refused(format!(
                "cannot hold item {item}: the editor's shortest clip lasts {} ticks",
                MIN_CLIP_DURATION.ticks()
            )));
        }
        if wide(source_in) + wide(duration) > wide(length) {
            return Err(refused(format!(
                "cannot show item {item} exactly: it uses its medium up to tick {}, and the file holds {}",
                wide(source_in) + wide(duration),
                length.ticks()
            )));
        }
        Ok(())
    };

    let mut timeline = Timeline::with_tracks(plan.sound.len() + 1);
    let picture = plan.sound.len();
    timeline.tracks[picture].hidden = plan.picture_hidden;
    for clip in &plan.picture {
        let (id, length) = find(&clip.media_id, MediumKind::Video)?;
        placed(&clip.item_id, clip.source_in, clip.duration, length)?;
        ticks(wide(clip.start) + wide(clip.duration), "an item's end")?;
        // A video track outputs no sound: the clip takes the picture only.
        let source = ClipSource::Media {
            media: id,
            video_stream: Some(0),
            audio_stream: None,
        };
        let mut placed = Clip::new(
            clip.start,
            clip.duration,
            source,
            clip.source_in,
            Some(length),
        );
        // A fade through black is one transition between two clips in the editor,
        // twice as long as each half and centred on the cut. Without an easing its
        // two ramps are straight, as the package defines them.
        for cut in &plan.cuts {
            let CutKind::FadeThroughBlack { half } = cut.kind else {
                continue;
            };
            let fade = Some(Transition {
                kind: TransitionKind::FadeThroughBlack,
                duration: ticks(2 * wide(half), "a fade")?,
                easing: None,
            });
            if cut.from == clip.item_id {
                placed.transitions.end = fade;
            }
            if cut.to == clip.item_id {
                placed.transitions.start = fade;
            }
        }
        timeline
            .insert_clip(picture, placed)
            .map_err(|error| refused(format!("cannot place item {}: {error}", clip.item_id)))?;
    }
    // The editor fits the transitions of a clip into the clip and shortens them
    // when they do not fit, counting a fade between two clips fully on both. What
    // it holds now must be what the plan says.
    for cut in &plan.cuts {
        let CutKind::FadeThroughBlack { half } = cut.kind else {
            continue;
        };
        let track = &timeline.tracks[picture];
        let held = track
            .clips
            .iter()
            .position(|clip| clip.end() == cut.at)
            .and_then(|index| track.transition_between(index));
        let exact = held.is_some_and(|held| {
            held.kind == TransitionKind::FadeThroughBlack
                && wide(held.duration) == 2 * wide(half)
                && held.easing.is_none()
        });
        if !exact {
            return Err(refused(format!(
                "cannot hold the fade between {} and {} exactly: the editor needs twice the two fades of a clip to fit into the clip ({} ticks for this one)",
                cut.from,
                cut.to,
                2 * wide(half)
            )));
        }
    }

    let mut notes = Vec::new();
    let (mut faded, mut muted) = (Vec::new(), Vec::new());
    for (number, track) in plan.sound.iter().enumerate() {
        // Stored from the lowest layer up.
        let index = plan.sound.len() - 1 - number;
        let stored = &mut timeline.tracks[index];
        stored.name = Some(track.track_id.clone());
        stored.volume = linear_gain(track.gain_db) as f32;
        stored.muted = track.muted;
        for clip in &track.clips {
            let (id, length) = find(&clip.media_id, MediumKind::Audio)?;
            placed(&clip.item_id, clip.source_in, clip.duration, length)?;
            ticks(wide(clip.start) + wide(clip.duration), "an item's end")?;
            let source = ClipSource::Media {
                media: id,
                video_stream: None,
                audio_stream: Some(0),
            };
            let mut placed = Clip::new(
                clip.start,
                clip.duration,
                source,
                clip.source_in,
                Some(length),
            );
            placed.audio.volume = envelope(clip)?;
            if clip.muted {
                muted.push(clip.item_id.clone());
            } else if clip.fade_in > Time::ZERO || clip.fade_out > Time::ZERO {
                faded.push(clip.item_id.clone());
            }
            timeline
                .insert_clip(index, placed)
                .map_err(|error| refused(format!("cannot place item {}: {error}", clip.item_id)))?;
        }
    }
    for (kind, objects) in [(NoteKind::SoundFades, faded), (NoteKind::MutedItems, muted)] {
        if !objects.is_empty() {
            notes.push(Note { kind, objects });
        }
    }

    if let Some(captions) = &plan.captions {
        let lowered = cues(
            &mut timeline,
            captions,
            [plan.canvas.width, plan.canvas.height],
        )?;
        let mut kinds = vec![NoteKind::CaptionLanguage];
        if lowered {
            kinds.push(NoteKind::CaptionPlacement);
        }
        for kind in kinds {
            notes.push(Note {
                kind,
                objects: Vec::new(),
            });
        }
    }
    for marker in &plan.markers {
        timeline.add_marker(marker.time, marker.label.clone());
    }
    timeline
        .validate()
        .map_err(|reason| refused(format!("cannot hold the timeline: {reason}")))?;
    project.timeline = timeline;
    project
        .validate_media_references()
        .map_err(|reason| refused(format!("cannot hold the media: {reason}")))?;
    Ok(Imported { project, notes })
}

/// The gain of a sound item over its length: the item gain, and the fades as
/// straight ramps of the amplitude from and to zero (spec 9.8). The editor
/// interpolates a volume keyframe segment linearly when its easing says so.
fn envelope(clip: &SoundClip) -> Result<Animatable<f32>, Report> {
    if clip.muted {
        return Ok(Animatable::constant(0.0));
    }
    let gain = linear_gain(clip.gain_db) as f32;
    if clip.fade_in == Time::ZERO && clip.fade_out == Time::ZERO {
        return Ok(Animatable::constant(gain));
    }
    let fade_out = ticks(wide(clip.duration) - wide(clip.fade_out), "a fade")?;
    if clip.fade_in > fade_out {
        // Admission holds the two fades inside the item (SEM-015).
        return Err(refused("cannot hold fades longer than their item".into()));
    }
    let key = |time: Time, value: f32| Keyframe {
        time,
        value,
        easing: Easing::Linear,
    };
    let mut keys = vec![key(
        Time::ZERO,
        if clip.fade_in > Time::ZERO { 0.0 } else { gain },
    )];
    for (time, value) in [
        (clip.fade_in, gain),
        (fade_out, gain),
        (
            clip.duration,
            if clip.fade_out > Time::ZERO {
                0.0
            } else {
                gain
            },
        ),
    ] {
        // Never two keyframes at one time: a fade of no length adds none.
        if keys.last().is_some_and(|last| last.time < time) {
            keys.push(key(time, value));
        }
    }
    Ok(Animatable {
        value: gain,
        keyframes: keys,
    })
}

/// The cues of the package as captions of the editor. Whether any of them stands
/// higher than the package puts it, because the editor cannot place it that low.
///
/// The package places the baseline of the last line (`bottomFraction` of the canvas
/// height above the lower edge, spec 9.9); the editor places the lower edge of the
/// text box. With the text at the bottom of a box without padding, that edge is the
/// lower edge of the last line, and the baseline lies above it by what the text
/// layout says for this text in the font the editor draws captions with. Each cue
/// gets the margin that puts its baseline where the package has it.
fn cues(timeline: &mut Timeline, captions: &Captions, canvas: [u32; 2]) -> Result<bool, Report> {
    let style = caption_style(&captions.style, canvas[1])?;
    let baseline = (captions.style.bottom_fraction * f64::from(canvas[1])) as f32;
    let mut lowered = false;
    for cue in &captions.cues {
        let id = timeline.captions.add(cue.start, cue.end, cue.text.clone());
        let mut own = style.clone();
        let mut text = own.text.clone();
        text.text.clone_from(&cue.text);
        // The width of the editor's caption box (`Caption::annotation`).
        let width = canvas[0] as f32 * 0.9;
        let above = ct_draw::last_baseline_above_text_bottom(&text, width).unwrap_or(0.0);
        own.margin = baseline - above;
        if own.margin < 0.0 {
            own.margin = 0.0;
            lowered = true;
        }
        let stored = timeline
            .captions
            .cues
            .iter_mut()
            .find(|stored| stored.id == id);
        stored.expect("the cue just added").style = own;
    }
    Ok(lowered)
}

/// The core caption style in canvas pixels: no background, no padding, the text at
/// the bottom of a box nine tenths of the canvas wide (which the editor's caption
/// box always is and the profile requires of the package). `sizeFraction` is the
/// height of the em square (spec 9.9, OI-40), which is what the editor's font size
/// is: its text layout scales a font by size over units per em. The margin is set
/// per cue.
fn caption_style(style: &PackageStyle, canvas_height: u32) -> Result<CaptionStyle, Report> {
    let pixels = |fraction: f64| (fraction * f64::from(canvas_height)) as f32;
    let colour = |text: &str| {
        colour(text).ok_or_else(|| refused(format!("cannot read the caption colour {text}")))
    };
    let outline = match (&style.outline_color, style.outline_width) {
        (Some(color), Some(width)) if width > 0.0 => Some(Stroke {
            color: colour(color)?,
            width: pixels(width),
            dashed: false,
        }),
        _ => None,
    };
    Ok(CaptionStyle {
        text: TextBlock {
            size: pixels(style.size_fraction),
            color: colour(&style.text_color)?,
            outline,
            padding: 0.0,
            valign: VAlign::Bottom,
            ..TextBlock::default()
        },
        background: None,
        margin: pixels(style.bottom_fraction),
    })
}

/// `#RRGGBB` as an opaque colour.
fn colour(text: &str) -> Option<Rgba> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    let part = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some([part(0)?, part(2)?, part(4)?, 255])
}
