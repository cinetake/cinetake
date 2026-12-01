//! Seeded random edits of timelines holding recordings (R11 with E5).
//!
//! Each case builds a timeline with one to three recordings (screen picture,
//! microphone, system audio and an optional webcam a frame shorter, longer or as long;
//! some microphones in files of their own, some screens playing the system audio as
//! recordings before R11 were placed), unrelated colors, pictures and music, captions
//! and random magnetic and locked tracks, then applies random edits through the public
//! API the editor uses, the way the editor calls it, with saving and loading and undo
//! (snapshots, as the editor keeps them) in between. After every step the invariants of
//! [`check`] hold:
//!
//! - nothing panics and the timeline validates (no clip before zero, no overlaps, one
//!   clock per sync group); every sync group, also in nested timelines, has at least
//!   two members;
//! - an edit that fails leaves the timeline as it was;
//! - an edit keeps the id and the members of every sync group it does not touch, never
//!   merges groups and never adds clips that were there before to one (a sound detached
//!   from its picture and a clip inserted next to a recording part aside); the members
//!   of a group that stay on unlocked tracks still start together at the same media
//!   time and speed; Lock and Link change no group, Unlink only the unlinked clips';
//! - edit groups hold their clip, are symmetric and partition the clips, and a clip on
//!   a locked track without edit partners has none; tracks that stay locked do not
//!   change but for a part leaving its group;
//! - a split cuts every part of the recording and gives the right-hand parts of a group
//!   one new group; pasted copies of a group form one new group and play in sync; a
//!   detached sound takes its picture's group; saving and loading changes nothing;
//! - lengthening a recording by an edge shortens no part, shortening lengthens none.
//!
//! A failing case is shrunk to a minimal list of setup steps and edits and reported
//! with its seed, once per kind of failure. `CT_PROPERTY_SEEDS` sets how many seeds run
//! (for long runs, e.g. 100000 in about two minutes), `CT_PROPERTY_SEED_START` the
//! first.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;
use crate::time::TICKS_PER_SECOND;
use crate::{FrameRate, MediaId, Speed};

/// Seeds run by default: a few seconds in the test profile.
const DEFAULT_SEEDS: u64 = 1200;

const FRAME: i64 = TICKS_PER_SECOND / 30;
const RATE: FrameRate = FrameRate::FPS_30;

/// SplitMix64.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }

    /// `lo..=hi`.
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as u64) as i64
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u64) as usize]
    }

    /// A time of up to `frames` frames: mostly on a frame, sometimes between frames or
    /// a few ticks off one.
    fn time(&mut self, frames: i64) -> Time {
        let base = self.range(0, frames) * FRAME;
        Time(match self.below(10) {
            0 => base + self.range(-FRAME / 2, FRAME / 2),
            1 => base + self.range(-3, 3),
            _ => base,
        })
    }

    /// A signed time of up to `frames` frames either way.
    fn delta(&mut self, frames: i64) -> Time {
        let t = self.time(frames);
        if self.chance(50) { -t } else { t }
    }

    fn edge(&mut self) -> Edge {
        if self.chance(50) {
            Edge::Start
        } else {
            Edge::End
        }
    }

    fn speed(&mut self) -> Speed {
        if self.chance(80) {
            self.pick(&Speed::STEPS)
        } else {
            Speed::from_ppm(self.range(100_000, 10_000_000) as u32)
        }
    }
}

/// A step that builds the timeline (times in frames).
#[derive(Debug, Clone)]
enum Setup {
    /// A recording placed as the editor places one, from track `track` up: the screen
    /// picture, the microphone (`mic_file`: in a file of its own), the system audio and
    /// a webcam `webcam` frames longer (or shorter), all from source time 0.
    /// With `combined`, the screen clip plays the system audio too, as recordings
    /// before R11 were placed (no separate system audio part).
    Recording {
        track: usize,
        start: i64,
        len: i64,
        mic_file: bool,
        system: bool,
        combined: bool,
        webcam: Option<i64>,
    },
    Color {
        track: usize,
        start: i64,
        len: i64,
    },
    /// A picture: a video file without a length.
    Picture {
        track: usize,
        start: i64,
        len: i64,
    },
    /// Music from `source_in` frames into a long file.
    Music {
        track: usize,
        start: i64,
        len: i64,
        source_in: i64,
    },
    Caption {
        start: i64,
        len: i64,
    },
    Magnetic(usize),
    Lock(usize),
}

/// An edit as the editor makes it. Clips are picked by their index in
/// [`Timeline::all_clip_ids`] (modulo their number), so an edit stays meaningful
/// when shrinking removes others.
#[derive(Debug, Clone)]
enum Op {
    Split(Vec<usize>, Time),
    Delete(Vec<usize>),
    Ripple(Vec<usize>),
    DeleteRange(Time, Time, bool),
    Move(Vec<usize>, Time, isize),
    Trim(usize, Edge, Time),
    /// An edge drag (D4).
    Extend(usize, Edge, Time),
    /// Speed of the clip and its partners.
    SetSpeed(usize, Speed),
    /// Ctrl+drag of an edge of the clip and its partners.
    Retime(usize, Edge, Time),
    SpeedRange(Time, Time, Speed),
    Freeze(Time, Time),
    Hold(usize, Edge, Time),
    /// A color clip.
    Insert(usize, Time, Time),
    /// Copy the clip, paste at a time onto a track.
    CopyPaste(Vec<usize>, Time, usize),
    /// Copy a range of all tracks, paste it at a time onto a track.
    CopyRange(Time, Time, Time, usize),
    Magnetic(usize, bool),
    /// Lock or unlock a track.
    Lock(usize),
    Link(usize, usize),
    Unlink(usize),
    StillLength(usize, Time),
    /// Group the selection, or with `true` its edit groups (E11).
    Group(Vec<usize>, bool),
    /// Ungroup a Group clip (picked among them).
    Ungroup(usize),
    /// Detach the sound of a clip with a picture and a sound (picked among them).
    Detach(usize),
    /// Insert a copy of a media clip with its link and without a group where it starts,
    /// onto a track (the insertion rule).
    InsertLinked(usize, usize),
    /// Save the project and load it again.
    SaveLoad,
    /// Go back to the timeline before the last edit.
    Undo,
}

impl Op {
    fn name(&self) -> &'static str {
        match self {
            Op::Split(..) => "split",
            Op::Delete(_) => "delete_clips",
            Op::Ripple(_) => "ripple_delete_clips",
            Op::DeleteRange(..) => "delete_range",
            Op::Move(..) => "move_clips",
            Op::Trim(..) => "trim",
            Op::Extend(..) => "extend_edge",
            Op::SetSpeed(..) => "set_speed",
            Op::Retime(..) => "retime_edge",
            Op::SpeedRange(..) => "speed_range",
            Op::Freeze(..) => "freeze_frame",
            Op::Hold(..) => "hold_frames",
            Op::Insert(..) => "insert_clip",
            Op::CopyPaste(..) => "copy_clips+paste",
            Op::CopyRange(..) => "copy_range+paste",
            Op::Magnetic(..) => "set_magnetic",
            Op::Lock(_) => "lock",
            Op::Link(..) => "link_clips",
            Op::Unlink(_) => "unlink_clips",
            Op::StillLength(..) => "set_still_length",
            Op::Group(..) => "group_clips",
            Op::Ungroup(_) => "ungroup_clip",
            Op::Detach(_) => "detach_audio",
            Op::InsertLinked(..) => "insert_clip (linked)",
            Op::SaveLoad => "save and load",
            Op::Undo => "undo",
        }
    }

    /// Whether the op edits the timeline (as opposed to locking a track, saving and
    /// loading, or going back): the invariants about what an edit changes apply.
    fn edits(&self) -> bool {
        !matches!(self, Op::Lock(_) | Op::SaveLoad | Op::Undo)
    }
}

#[derive(Debug, Clone)]
struct Case {
    tracks: usize,
    setup: Vec<Setup>,
    ops: Vec<Op>,
}

fn frames(n: i64) -> Time {
    Time(n * FRAME)
}

fn generate(seed: u64) -> Case {
    let mut rng = Rng(seed);
    let tracks = rng.range(4, 6) as usize;
    let mut setup = Vec::new();
    let mut at = rng.range(0, 60);
    for _ in 0..rng.range(1, 3) {
        let len = rng.range(30, 180);
        let webcam = rng
            .chance(70)
            .then(|| rng.pick(&[-3, -1, -1, 0, 0, 0, 1, 1, 3]));
        let track = if rng.chance(80) {
            0
        } else {
            rng.range(0, 2) as usize
        };
        setup.push(Setup::Recording {
            track,
            start: at,
            len,
            mic_file: rng.chance(30),
            system: rng.chance(80),
            combined: rng.chance(30),
            webcam,
        });
        at += len + rng.pick(&[0, 0, 15, 45]);
    }
    for _ in 0..rng.range(0, 4) {
        let track = rng.below(tracks as u64 + 1) as usize;
        let start = rng.range(0, 400);
        let len = rng.range(5, 90);
        setup.push(match rng.below(3) {
            0 => Setup::Color { track, start, len },
            1 => Setup::Picture { track, start, len },
            _ => Setup::Music {
                track,
                start,
                len,
                source_in: rng.range(0, 60),
            },
        });
    }
    for _ in 0..rng.range(0, 3) {
        setup.push(Setup::Caption {
            start: rng.range(0, 400),
            len: rng.range(5, 60),
        });
    }
    for track in 0..tracks {
        if rng.chance(20) {
            setup.push(Setup::Magnetic(track));
        }
        if rng.chance(12) {
            setup.push(Setup::Lock(track));
        }
    }
    let mut ops = Vec::new();
    for _ in 0..rng.range(20, 60) {
        let clip = rng.below(64) as usize;
        let track = rng.below(tracks as u64 + 1) as usize;
        ops.push(match rng.below(28) {
            0 | 1 => {
                let mut ids = vec![clip];
                if rng.chance(25) {
                    ids.push(rng.below(64) as usize);
                }
                Op::Split(ids, rng.time(400))
            }
            2 => Op::Delete(selection(&mut rng, clip)),
            3 => Op::Ripple(selection(&mut rng, clip)),
            4 => {
                let start = rng.time(400);
                Op::DeleteRange(start, start + rng.time(60) + Time(1), rng.chance(50))
            }
            5 | 6 => {
                let tracks = if rng.chance(70) {
                    0
                } else {
                    rng.pick(&[-1, 1, 2])
                };
                Op::Move(selection(&mut rng, clip), rng.delta(120), tracks)
            }
            7 => Op::Trim(clip, rng.edge(), rng.time(450)),
            8 | 9 => Op::Extend(clip, rng.edge(), rng.time(450)),
            10 => Op::SetSpeed(clip, rng.speed()),
            11 => Op::Retime(clip, rng.edge(), rng.time(450)),
            12 => {
                let start = rng.time(400);
                Op::SpeedRange(start, start + rng.time(90) + Time(1), rng.speed())
            }
            13 => Op::Freeze(rng.time(400), rng.time(60) + Time(1)),
            14 => Op::Hold(clip, rng.edge(), rng.time(60) + Time(1)),
            15 => Op::Insert(track, rng.time(400), rng.time(60) + Time(1)),
            16 => Op::CopyPaste(
                selection(&mut rng, clip),
                rng.time(500).clamp_min(Time::ZERO),
                track,
            ),
            17 => Op::Magnetic(track, rng.chance(50)),
            18 => Op::Lock(track),
            19 => {
                if rng.chance(60) {
                    Op::Link(clip, rng.below(64) as usize)
                } else {
                    Op::Unlink(clip)
                }
            }
            20 => Op::StillLength(clip, rng.time(60) + Time(1)),
            21 => Op::Group(selection(&mut rng, clip), rng.chance(60)),
            22 => Op::Ungroup(clip),
            23 => Op::Detach(clip),
            24 => Op::InsertLinked(clip, track),
            25 => Op::SaveLoad,
            26 => {
                let start = rng.time(400);
                let end = start + rng.time(60) + Time(1);
                Op::CopyRange(start, end, rng.time(500).clamp_min(Time::ZERO), track)
            }
            _ => Op::Undo,
        });
    }
    Case { tracks, setup, ops }
}

fn media_clip(
    media: u64,
    video: Option<usize>,
    audio: Option<usize>,
    start: Time,
    len: Time,
) -> Clip {
    Clip::new(
        start,
        len,
        ClipSource::Media {
            media: MediaId(media),
            video_stream: video,
            audio_stream: audio,
        },
        Time::ZERO,
        Some(len),
    )
}

fn ensure_track(tl: &mut Timeline, track: usize) {
    while tl.tracks.len() <= track {
        tl.add_track(tl.tracks.len());
    }
}

fn build(case: &Case) -> Timeline {
    let mut tl = Timeline::with_tracks(case.tracks);
    for (index, step) in case.setup.iter().enumerate() {
        let media = 1000 * (index as u64 + 1);
        match *step {
            Setup::Recording {
                track,
                start,
                len,
                mic_file,
                system,
                combined,
                webcam,
            } => {
                let (start, length) = (frames(start), frames(len));
                let link = Some(tl.new_link_id());
                let screen_sound = (system && combined).then_some(2);
                let mut parts = vec![media_clip(media, Some(0), screen_sound, start, length)];
                parts.push(if mic_file {
                    media_clip(media + 50, None, Some(0), start, length)
                } else {
                    media_clip(media, None, Some(1), start, length)
                });
                if system && !combined {
                    parts.push(media_clip(media, None, Some(2), start, length));
                }
                if let Some(extra) = webcam {
                    parts.push(media_clip(
                        media + 100,
                        Some(0),
                        None,
                        start,
                        frames(len + extra),
                    ));
                }
                for (offset, part) in parts.into_iter().enumerate() {
                    ensure_track(&mut tl, track + offset);
                    let _ = tl.insert_clip(track + offset, Clip { link, ..part });
                }
            }
            Setup::Color { track, start, len } => {
                ensure_track(&mut tl, track);
                let clip = Clip::new(
                    frames(start),
                    frames(len),
                    ClipSource::Color([200, 0, 0, 255]),
                    Time::ZERO,
                    None,
                );
                let _ = tl.insert_clip(track, clip);
            }
            Setup::Picture { track, start, len } => {
                ensure_track(&mut tl, track);
                let mut clip = media_clip(media, Some(0), None, frames(start), frames(len));
                clip.source_len = None;
                let _ = tl.insert_clip(track, clip);
            }
            Setup::Music {
                track,
                start,
                len,
                source_in,
            } => {
                ensure_track(&mut tl, track);
                let mut clip = media_clip(media, None, Some(0), frames(start), frames(len));
                clip.source_in = frames(source_in);
                clip.source_len = Some(frames(source_in + len + 300));
                let _ = tl.insert_clip(track, clip);
            }
            Setup::Caption { start, len } => {
                tl.captions
                    .add(frames(start), frames(start + len), "said".into());
            }
            Setup::Magnetic(track) => {
                let _ = tl.set_magnetic(track.min(tl.tracks.len() - 1), true);
            }
            Setup::Lock(track) => {
                let track = track.min(tl.tracks.len() - 1);
                tl.tracks[track].locked = true;
            }
        }
    }
    tl
}

fn pick(tl: &Timeline, index: usize) -> Option<ClipId> {
    let ids = tl.all_clip_ids();
    (!ids.is_empty()).then(|| ids[index % ids.len()])
}

/// A clip among those `fits`, picked by `index` modulo their number.
fn pick_among(tl: &Timeline, index: usize, fits: impl Fn(&Clip) -> bool) -> EditResult<ClipId> {
    let ids: Vec<ClipId> = tl
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| fits(clip))
        .map(|clip| clip.id)
        .collect();
    if ids.is_empty() {
        Err(EditError::Nothing)
    } else {
        Ok(ids[index % ids.len()])
    }
}

/// The selected clips (each once), as the editor's selection holds them.
fn picked(tl: &Timeline, picks: &[usize]) -> EditResult<Vec<ClipId>> {
    let mut ids: Vec<ClipId> = Vec::new();
    for id in picks.iter().filter_map(|p| pick(tl, *p)) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        Err(EditError::Nothing)
    } else {
        Ok(ids)
    }
}

/// One clip, sometimes with one or two more.
fn selection(rng: &mut Rng, first: usize) -> Vec<usize> {
    let mut picks = vec![first];
    while picks.len() < 3 && rng.chance(20) {
        picks.push(rng.below(64) as usize);
    }
    picks
}

fn pick_track(tl: &Timeline, index: usize) -> usize {
    index % tl.tracks.len().max(1)
}

/// `ids` with the clips edited with them, followed by the clips that play in sync with
/// them, as the editor's speed commands and drags take them.
fn with_partners(tl: &Timeline, ids: &[ClipId]) -> Vec<ClipId> {
    let mut all = tl.edit_group_ids(ids);
    let partners = tl.linked_partners(&all);
    all.extend(partners);
    all
}

/// Applies `op` as the editor does; `Nothing` when it does not apply.
fn apply(tl: &mut Timeline, op: &Op) -> EditResult<()> {
    let clip = |index: usize| pick(tl, index).ok_or(EditError::Nothing);
    match op {
        Op::Split(picks, at) => {
            let ids: Vec<ClipId> = picks.iter().filter_map(|p| pick(tl, *p)).collect();
            tl.split(&ids, *at).map(drop)
        }
        Op::Delete(picks) => {
            let ids = picked(tl, picks)?;
            tl.delete_clips(&ids).map(drop)
        }
        Op::Ripple(picks) => {
            let ids = picked(tl, picks)?;
            tl.ripple_delete_clips(&ids).map(drop)
        }
        Op::DeleteRange(start, end, ripple) => tl.delete_range(*start, *end, None, *ripple),
        Op::Move(picks, delta, tracks) => {
            let ids = picked(tl, picks)?;
            tl.move_clips(&ids, *delta, *tracks)
        }
        Op::Trim(p, edge, at) => {
            let id = clip(*p)?;
            match edge {
                Edge::Start => tl.trim_start(id, *at).map(drop),
                Edge::End => tl.trim_end(id, *at).map(drop),
            }
        }
        Op::Extend(p, edge, at) => {
            let id = clip(*p)?;
            tl.extend_edge(id, *edge, *at, RATE).map(drop)
        }
        Op::SetSpeed(p, speed) => {
            let id = clip(*p)?;
            if !tl.clip(id).is_some_and(Clip::can_change_speed) {
                return Err(EditError::Nothing);
            }
            let group = with_partners(tl, &[id]);
            tl.set_speed(&group, *speed, Some(RATE))
        }
        Op::Retime(p, edge, at) => {
            let id = clip(*p)?;
            if !tl.clip(id).is_some_and(Clip::can_change_speed) {
                return Err(EditError::Nothing);
            }
            let group = with_partners(tl, &[id]);
            tl.retime_edge(&group, *edge, *at).map(drop)
        }
        Op::SpeedRange(start, end, speed) => tl
            .speed_range(*start, *end, *speed, Some(RATE), None)
            .map(drop),
        Op::Freeze(at, length) => tl.freeze_frame(*at, *length).map(drop),
        Op::Hold(p, edge, length) => {
            let id = clip(*p)?;
            if !tl.clip(id).is_some_and(Clip::can_hold_frame) {
                return Err(EditError::Nothing);
            }
            tl.hold_frames(&[id], *edge, *length, RATE).map(drop)
        }
        Op::Insert(track, start, len) => {
            let track = pick_track(tl, *track);
            let clip = Clip::new(
                *start,
                *len,
                ClipSource::Color([0, 0, 200, 255]),
                Time::ZERO,
                None,
            );
            tl.insert_clip(track, clip).map(drop)
        }
        Op::CopyPaste(picks, at, track) => {
            let ids = picked(tl, picks)?;
            let content = tl.copy_clips(&ids);
            let track = pick_track(tl, *track);
            tl.paste(&content, *at, track).map(drop)
        }
        Op::CopyRange(start, end, at, track) => {
            let content = tl.copy_range(*start, *end);
            if content.clips.is_empty() {
                return Err(EditError::Nothing);
            }
            let track = pick_track(tl, *track);
            tl.paste(&content, *at, track).map(drop)
        }
        Op::Magnetic(track, on) => {
            let track = pick_track(tl, *track);
            tl.set_magnetic(track, *on)
        }
        Op::Lock(track) => {
            let track = pick_track(tl, *track);
            tl.tracks[track].locked = !tl.tracks[track].locked;
            Ok(())
        }
        Op::Link(a, b) => {
            let (a, b) = (clip(*a)?, clip(*b)?);
            tl.link_clips(&[a, b]).map(drop)
        }
        Op::Unlink(p) => {
            let id = clip(*p)?;
            tl.unlink_clips(&[id])
        }
        Op::StillLength(p, length) => {
            let id = clip(*p)?;
            if !tl.clip(id).is_some_and(Clip::is_still) {
                return Err(EditError::Nothing);
            }
            tl.set_still_length(id, *length)
        }
        Op::Group(picks, whole) => {
            let mut ids = picked(tl, picks)?;
            if *whole {
                ids = tl.edit_group_ids(&ids);
            }
            tl.group_clips(&ids).map(drop)
        }
        Op::Ungroup(p) => {
            let id = pick_among(tl, *p, |c| matches!(c.source, ClipSource::Group(_)))?;
            tl.ungroup_clip(id).map(drop)
        }
        Op::Detach(p) => {
            let id = pick_among(tl, *p, |c| c.source.has_video() && c.source.has_audio())?;
            tl.detach_audio(id).map(drop)
        }
        Op::InsertLinked(p, track) => {
            let id = pick_among(tl, *p, |c| {
                c.link.is_some() && matches!(c.source, ClipSource::Media { .. })
            })?;
            let mut copy = tl.clip(id).expect("picked").clone();
            copy.id = ClipId(0);
            copy.sync_group = None;
            copy.edit_link = None;
            copy.auto_sync_disabled = false;
            copy.markers.clear();
            let track = pick_track(tl, *track);
            tl.insert_clip(track, copy).map(drop)
        }
        Op::SaveLoad => {
            let mut project = crate::Project::default();
            project.timeline = tl.clone();
            let json = project.to_json(None).expect("saves");
            let loaded = crate::Project::from_json(&json, None).expect("loads");
            assert_eq!(
                loaded.to_json(None).expect("saves again"),
                json,
                "saved twice"
            );
            *tl = loaded.timeline;
            Ok(())
        }
        // The runner goes back; there is nothing to do here.
        Op::Undo => Err(EditError::Nothing),
    }
}

/// What a part plays when: its start, media time and speed.
fn clock(clip: &Clip) -> (Time, Time, Speed) {
    (clip.start, clip.source_in, clip.speed)
}

/// The clips of each sync group of `tl` (on every track), by group.
fn sync_members(tl: &Timeline) -> HashMap<SyncGroupId, Vec<ClipId>> {
    let mut groups: HashMap<SyncGroupId, Vec<ClipId>> = HashMap::new();
    for clip in tl.tracks.iter().flat_map(|track| &track.clips) {
        if let Some(group) = clip.sync_group {
            groups.entry(group).or_default().push(clip.id);
        }
    }
    groups
}

/// Where each clip of `tl` is: (track id, clip).
fn clips_by_id(tl: &Timeline) -> HashMap<ClipId, (TrackId, &Clip)> {
    tl.tracks
        .iter()
        .flat_map(|track| {
            track
                .clips
                .iter()
                .map(move |clip| (clip.id, (track.id, clip)))
        })
        .collect()
}

/// Whether the track `id` is locked in `tl` (`None`: gone).
fn locked(tl: &Timeline, id: TrackId) -> Option<bool> {
    tl.tracks.iter().find(|t| t.id == id).map(|t| t.locked)
}

/// A sync group with fewer than two members or members on several clocks, here or in a
/// nested timeline.
fn broken_group(tl: &Timeline) -> Option<String> {
    for (group, members) in sync_members(tl) {
        let clips: Vec<&Clip> = members.iter().filter_map(|id| tl.clip(*id)).collect();
        if clips.len() < 2 {
            return Some(format!("{group:?} has one member: {members:?}"));
        }
        if clips.iter().any(|c| clock(c) != clock(clips[0])) {
            return Some(format!("{group:?} plays on several clocks"));
        }
    }
    tl.tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find_map(|clip| match &clip.source {
            ClipSource::Group(group) => broken_group(&group.timeline),
            _ => None,
        })
}

/// A broken invariant: `kind` names it (failures of one kind are one finding).
#[derive(Debug, Clone)]
struct Violation {
    kind: String,
    detail: String,
}

fn violation(kind: &str, op: &Op, detail: String) -> Violation {
    Violation {
        kind: format!("{kind} after {}", op.name()),
        detail,
    }
}

/// The invariants after `op` turned `before` into `after` with `result`.
fn check(
    before: &Timeline,
    after: &Timeline,
    op: &Op,
    result: &EditResult<()>,
) -> Option<Violation> {
    if let Err(error) = after.validate() {
        return Some(violation("validate", op, error));
    }
    if let Some(detail) = broken_group(after) {
        return Some(violation("a sync group is broken", op, detail));
    }
    if let Err(error) = result {
        // Handing out an identifier is no change.
        let mut unchanged = after.clone();
        unchanged.next_id = before.next_id;
        if unchanged != *before {
            return Some(violation(
                "an error changed the timeline",
                op,
                format!("{error:?}"),
            ));
        }
        return None;
    }
    if let Some(found) = check_edit_groups(after, op) {
        return Some(found);
    }
    // Undo puts back what the edit before changed, on locked tracks too.
    if !matches!(op, Op::Undo)
        && let Some(found) = check_locked_tracks(before, after, op)
    {
        return Some(found);
    }
    if op.edits() {
        if let Some(found) = check_membership(before, after, op) {
            return Some(found);
        }
        if let Some(found) = check_clocks(before, after, op) {
            return Some(found);
        }
    }
    check_op(before, after, op)
}

/// Edit groups: each holds its clip once, they are symmetric and partition the clips,
/// and a clip on a locked track without edit partners takes nothing along.
fn check_edit_groups(after: &Timeline, op: &Op) -> Option<Violation> {
    let positions: HashMap<ClipId, usize> = after
        .tracks
        .iter()
        .enumerate()
        .flat_map(|(index, track)| track.clips.iter().map(move |clip| (clip.id, index)))
        .collect();
    let mut groups: HashMap<ClipId, HashSet<ClipId>> = HashMap::new();
    for id in after.all_clip_ids() {
        let group = after.edit_group_ids(&[id]);
        let set: HashSet<ClipId> = group.iter().copied().collect();
        if !set.contains(&id) || set.len() != group.len() {
            return Some(violation(
                "edit group without its clip or with repeats",
                op,
                format!("{id:?}: {group:?}"),
            ));
        }
        if after.tracks[positions[&id]].locked
            && after.edit_linked_ids(&[id]).len() == 1
            && set.len() > 1
        {
            return Some(violation(
                "a part on a locked track has partners",
                op,
                format!("{id:?}: {group:?}"),
            ));
        }
        groups.insert(id, set);
    }
    for (id, group) in &groups {
        for other in group {
            if !groups[other].contains(id) {
                return Some(violation(
                    "edit groups are not symmetric",
                    op,
                    format!("{other:?} in the group of {id:?} but not the reverse"),
                ));
            }
            if groups[other] != *group {
                return Some(violation(
                    "edit groups overlap",
                    op,
                    format!("{id:?}: {group:?}, {other:?}: {:?}", groups[other]),
                ));
            }
        }
    }
    None
}

/// Tracks that stay locked keep their clips as they are, but for a part that leaves its
/// group (alone, or under a new group with others left behind).
fn check_locked_tracks(before: &Timeline, after: &Timeline, op: &Op) -> Option<Violation> {
    let known: HashSet<SyncGroupId> = sync_members(before).into_keys().collect();
    for track in &before.tracks {
        let Some(now) = after.tracks.iter().find(|t| t.id == track.id) else {
            continue;
        };
        if !(track.locked && now.locked) {
            continue;
        }
        let masked = |clips: &[Clip]| -> Vec<Clip> {
            clips
                .iter()
                .map(|clip| Clip {
                    sync_group: None,
                    ..clip.clone()
                })
                .collect()
        };
        let changed = masked(&now.clips) != masked(&track.clips);
        let joined = track.clips.iter().zip(&now.clips).any(|(old, new)| {
            old.sync_group != new.sync_group && new.sync_group.is_some_and(|g| known.contains(&g))
        });
        if changed || joined {
            return Some(violation(
                "a locked track changed",
                op,
                format!("track {:?}", track.id),
            ));
        }
    }
    None
}

/// Membership changes only where the edit touched a group: untouched groups keep their
/// id and members, groups never merge and never take in clips that were there before
/// (a detached sound's picture and an inserted clip's partner aside), Lock and Link
/// change no group, and Unlink takes out exactly the unlinked clips (and a member left
/// alone).
fn check_membership(before: &Timeline, after: &Timeline, op: &Op) -> Option<Violation> {
    let (old, new) = (clips_by_id(before), clips_by_id(after));
    let (old_groups, new_groups) = (sync_members(before), sync_members(after));
    // The groups an op acts on besides those whose members it changes: Unlink's, and
    // those that Detach (the sound joins its picture's group, or pairs with it) and the
    // insertion rule (the clip joins a group, or pairs with a clip) put a new clip into.
    let mut touched: HashSet<SyncGroupId> = HashSet::new();
    // Clips that may join a group: the partners of such a new clip.
    let mut joining: HashSet<ClipId> = HashSet::new();
    if let Op::Unlink(p) = op
        && let Some(id) = pick(before, *p)
    {
        let unlinked = before.edit_linked_ids(&[id]);
        touched.extend(unlinked.iter().filter_map(|id| old[id].1.sync_group));
    }
    if matches!(op, Op::Detach(_) | Op::InsertLinked(..)) {
        for (id, (_, clip)) in &new {
            if let Some(group) = clip.sync_group
                && !old.contains_key(id)
            {
                touched.insert(group);
                joining.extend(new_groups[&group].iter().copied());
            }
        }
    }
    for (group, members) in &old_groups {
        let changed = members.iter().any(|id| match (old.get(id), new.get(id)) {
            (Some((track, a)), Some((now, b))) => {
                track != now
                    || a.start != b.start
                    || a.duration != b.duration
                    || a.source_in != b.source_in
                    || a.speed != b.speed
                    || a.source != b.source
            }
            _ => true,
        });
        if changed || touched.contains(group) {
            continue;
        }
        let mut kept = new_groups.get(group).cloned().unwrap_or_default();
        let mut was = members.clone();
        kept.sort();
        was.sort();
        if kept != was {
            return Some(violation(
                "an untouched group changed",
                op,
                format!("{group:?}: {was:?} -> {kept:?}"),
            ));
        }
    }
    for (group, members) in &new_groups {
        let mut from: HashSet<Option<SyncGroupId>> = HashSet::new();
        for id in members {
            if let Some((_, clip)) = old.get(id)
                && !(clip.sync_group.is_none() && joining.contains(id))
            {
                from.insert(clip.sync_group);
            }
        }
        if from.len() > 1 || from.contains(&None) {
            return Some(violation(
                "groups merged or took in a clip",
                op,
                format!("{group:?}: {members:?} from {from:?}"),
            ));
        }
    }
    match op {
        Op::Link(..) => {
            for (id, (_, clip)) in &new {
                if old
                    .get(id)
                    .is_some_and(|(_, c)| c.sync_group != clip.sync_group)
                {
                    return Some(violation("a link changed a group", op, format!("{id:?}")));
                }
            }
        }
        Op::Unlink(p) => {
            let unlinked: HashSet<ClipId> = pick(before, *p)
                .map(|id| before.edit_linked_ids(&[id]))
                .unwrap_or_default()
                .into_iter()
                .collect();
            for (id, (_, clip)) in &new {
                let Some((_, was)) = old.get(id) else {
                    continue;
                };
                let alone = was.sync_group.is_some_and(|g| !new_groups.contains_key(&g));
                let fine = if unlinked.contains(id) {
                    clip.sync_group.is_none()
                } else {
                    clip.sync_group == was.sync_group || (clip.sync_group.is_none() && alone)
                };
                if !fine {
                    return Some(violation(
                        "unlink changed another group",
                        op,
                        format!("{id:?}: {:?} -> {:?}", was.sync_group, clip.sync_group),
                    ));
                }
            }
        }
        _ => {}
    }
    None
}

/// The members of each group that stay on unlocked tracks still start together at the
/// same media time and speed.
fn check_clocks(before: &Timeline, after: &Timeline, op: &Op) -> Option<Violation> {
    let positions: HashMap<ClipId, usize> = after
        .tracks
        .iter()
        .enumerate()
        .flat_map(|(index, track)| track.clips.iter().map(move |clip| (clip.id, index)))
        .collect();
    let old = clips_by_id(before);
    for group in before.sync_groups() {
        let clips: Vec<&Clip> = group
            .iter()
            .filter(|id| {
                positions
                    .get(id)
                    .is_some_and(|track| !after.tracks[*track].locked)
                    && locked(before, old[id].0) == Some(false)
            })
            .filter_map(|id| after.clip(*id))
            .collect();
        let Some(first) = clips.first() else {
            continue;
        };
        if clips.iter().all(|clip| clock(clip) == clock(first)) {
            continue;
        }
        let spans: Vec<String> = clips
            .iter()
            .map(|c| {
                format!(
                    "{:?} track {} start {} in {} speed {}",
                    c.id,
                    positions[&c.id],
                    c.start.0,
                    c.source_in.0,
                    c.speed.ppm()
                )
            })
            .collect();
        // Classified, so that different causes count as different findings.
        let mut kind = String::from("a recording no longer plays in sync (");
        kind += if clips.iter().any(|c| c.speed != first.speed) {
            "speed"
        } else if clips.iter().any(|c| c.start != first.start) {
            "start"
        } else {
            "media time"
        };
        if clips.iter().all(|c| c.is_still()) {
            kind += ", stills";
        }
        if clips
            .iter()
            .any(|c| after.tracks[positions[&c.id]].magnetic)
        {
            kind += ", magnetic";
        }
        kind += ")";
        return Some(violation(&kind, op, spans.join("; ")));
    }
    None
}

/// What particular ops promise.
fn check_op(before: &Timeline, after: &Timeline, op: &Op) -> Option<Violation> {
    let known: HashSet<SyncGroupId> = sync_members(before).into_keys().collect();
    match op {
        // Trimming a recording: lengthening shortens no part, shortening lengthens none.
        Op::Trim(p, edge, time) | Op::Extend(p, edge, time) => {
            let id = pick(before, *p)?;
            let dragged = before.clip(id).expect("picked");
            let longer = match edge {
                Edge::Start => *time < dragged.start,
                Edge::End => *time > dragged.end(),
            };
            for member in before.edit_group_ids(&[id]) {
                let (Some(old), Some(new)) = (before.clip(member), after.clip(member)) else {
                    continue;
                };
                if (longer && new.duration < old.duration)
                    || (!longer && new.duration > old.duration)
                {
                    return Some(violation(
                        "a trim changed a part's length the other way",
                        op,
                        format!(
                            "{member:?}: {} -> {} (dragged {:?} to {})",
                            old.duration.0, new.duration.0, id, time.0
                        ),
                    ));
                }
            }
        }
        // A split cuts every part of the clicked clip's recording that crosses the time,
        // and the right-hand parts of each group form one new group.
        Op::Split(picks, at) => {
            let ids: Vec<ClipId> = picks.iter().filter_map(|p| pick(before, *p)).collect();
            for id in before.edit_group_ids(&ids) {
                let r = before.find(id).expect("in the group");
                let clip = &before.tracks[r.track].clips[r.index];
                let crosses =
                    clip.start + MIN_CLIP_DURATION <= *at && *at + MIN_CLIP_DURATION <= clip.end();
                if crosses
                    && !before.tracks[r.track].locked
                    && after.clip(id).is_some_and(|c| c.end() != *at)
                {
                    return Some(violation(
                        "a part of the recording was not cut",
                        op,
                        format!("{id:?}"),
                    ));
                }
            }
            for group in before.sync_groups() {
                let rights: Vec<&Clip> = group
                    .iter()
                    .filter_map(|id| {
                        let r = after.find(*id)?;
                        let next = after.tracks[r.track].clips.get(r.index + 1)?;
                        (before.clip(next.id).is_none() && next.start == *at).then_some(next)
                    })
                    .collect();
                let shared = rights.first().map(|first| first.sync_group);
                let one_new = match rights.len() {
                    0 => true,
                    1 => rights[0].sync_group.is_none(),
                    _ => {
                        shared.flatten().is_some_and(|g| !known.contains(&g))
                            && rights.iter().all(|c| Some(c.sync_group) == shared)
                    }
                };
                if !one_new {
                    let ids: Vec<(ClipId, Option<SyncGroupId>)> =
                        rights.iter().map(|c| (c.id, c.sync_group)).collect();
                    return Some(violation(
                        "the right-hand parts of a group are not one new group",
                        op,
                        format!("{ids:?}"),
                    ));
                }
            }
        }
        // Copies of each group form one new group of their own and play in sync. Paste
        // creates its clips in the order of the copied ones (identifiers only grow).
        Op::CopyPaste(picks, ..) => {
            let ids = picked(before, picks).ok()?;
            let content = before.copy_clips(&ids);
            let mut created: Vec<ClipId> = after
                .all_clip_ids()
                .into_iter()
                .filter(|id| before.clip(*id).is_none())
                .collect();
            created.sort();
            let mut copies: HashMap<SyncGroupId, Vec<&Clip>> = HashMap::new();
            for ((_, source), copy) in content.clips.iter().zip(&created) {
                if let (Some(group), Some(copy)) = (source.sync_group, after.clip(*copy)) {
                    copies.entry(group).or_default().push(copy);
                }
            }
            for (group, copies) in copies {
                let first = copies[0];
                let fine = if copies.len() == 1 {
                    first.sync_group.is_none()
                } else {
                    first.sync_group.is_some_and(|g| !known.contains(&g))
                        && copies
                            .iter()
                            .all(|c| c.sync_group == first.sync_group && clock(c) == clock(first))
                };
                if !fine {
                    let found: Vec<String> = copies
                        .iter()
                        .map(|c| {
                            format!(
                                "{:?} {:?} start {} in {}",
                                c.id, c.sync_group, c.start.0, c.source_in.0
                            )
                        })
                        .collect();
                    return Some(violation(
                        "pasted parts of a group are not one new group in sync",
                        op,
                        format!("copies of {group:?}: {}", found.join("; ")),
                    ));
                }
            }
        }
        // The sound takes its picture's group: a linked picture without one pairs with it.
        Op::Detach(p) => {
            let id =
                pick_among(before, *p, |c| c.source.has_video() && c.source.has_audio()).ok()?;
            let video = after.clip(id)?;
            let sound = after
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| before.clip(clip.id).is_none())?;
            let was = before.clip(id).expect("picked");
            let pairs = was.link.is_some() && was.edit_link.is_none() && !was.auto_sync_disabled;
            if sound.sync_group != video.sync_group
                || video.sync_group.is_some() != (was.sync_group.is_some() || pairs)
            {
                return Some(violation(
                    "a detached sound is not in its picture's group",
                    op,
                    format!("{:?} / {:?}", video.sync_group, sound.sync_group),
                ));
            }
        }
        // Lock changes no group.
        Op::Lock(_) => {
            let changed = after
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .any(|clip| {
                    before
                        .clip(clip.id)
                        .is_some_and(|was| was.sync_group != clip.sync_group)
                });
            if changed {
                return Some(violation("a lock changed a group", op, String::new()));
            }
        }
        // Loading what was saved gives the same timeline.
        Op::SaveLoad if after != before => {
            return Some(violation(
                "saving and loading changed the timeline",
                op,
                String::new(),
            ));
        }
        _ => {}
    }
    None
}

/// The first broken invariant of `case`: (edit index, violation).
fn run(case: &Case) -> Option<(usize, Violation)> {
    let built = catch_unwind(AssertUnwindSafe(|| build(case)));
    let mut tl = match built {
        Ok(tl) => tl,
        Err(payload) => {
            return Some((
                0,
                Violation {
                    kind: "panic while building".into(),
                    detail: panic_text(payload.as_ref()),
                },
            ));
        }
    };
    if let Err(error) = tl.validate() {
        return Some((
            0,
            Violation {
                kind: "invalid after building".into(),
                detail: error,
            },
        ));
    }
    // The timelines before each edit, as the editor's undo keeps them.
    let mut history: Vec<Timeline> = Vec::new();
    for (index, op) in case.ops.iter().enumerate() {
        let before = tl.clone();
        let result = if let Op::Undo = op {
            match history.pop() {
                Some(previous) => {
                    tl = previous;
                    Ok(Ok(()))
                }
                None => Ok(Err(EditError::Nothing)),
            }
        } else {
            catch_unwind(AssertUnwindSafe(|| apply(&mut tl, op)))
        };
        let result = match result {
            Ok(result) => result,
            Err(payload) => {
                return Some((
                    index,
                    Violation {
                        kind: format!("panic in {}", op.name()),
                        detail: panic_text(payload.as_ref()),
                    },
                ));
            }
        };
        if let Some(violation) = check(&before, &tl, op, &result) {
            return Some((index, violation));
        }
        if result.is_ok() && !matches!(op, Op::Undo | Op::SaveLoad) && tl != before {
            history.push(before);
        }
    }
    None
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default()
}

/// `case` with as few setup steps and edits as still break the invariant `kind`.
fn shrink(case: &Case, kind: &str) -> (Case, Violation) {
    let fails = |candidate: &Case| run(candidate).filter(|(_, v)| v.kind == kind);
    let mut best = case.clone();
    let (index, mut found) = fails(&best).expect("the case fails");
    best.ops.truncate(index + 1);
    loop {
        let mut changed = false;
        for i in (0..best.ops.len()).rev() {
            let mut candidate = best.clone();
            candidate.ops.remove(i);
            if let Some((index, v)) = fails(&candidate) {
                candidate.ops.truncate(index + 1);
                best = candidate;
                found = v;
                changed = true;
            }
        }
        for i in (0..best.setup.len()).rev() {
            let mut candidate = best.clone();
            candidate.setup.remove(i);
            if let Some((index, v)) = fails(&candidate) {
                candidate.ops.truncate(index + 1);
                best = candidate;
                found = v;
                changed = true;
            }
        }
        if best.tracks > 1 {
            let mut candidate = best.clone();
            candidate.tracks -= 1;
            if let Some((index, v)) = fails(&candidate) {
                candidate.ops.truncate(index + 1);
                best = candidate;
                found = v;
                changed = true;
            }
        }
        if !changed {
            return (best, found);
        }
    }
}

fn env(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[test]
fn random_edits_keep_recordings_in_sync_and_timelines_valid() {
    let start = env("CT_PROPERTY_SEED_START", 0);
    let count = env("CT_PROPERTY_SEEDS", DEFAULT_SEEDS);
    let mut failures: HashMap<String, (u64, Case, Violation)> = HashMap::new();
    let mut order = Vec::new();
    for seed in start..start + count {
        let case = generate(seed);
        let Some((_, violation)) = run(&case) else {
            continue;
        };
        if failures.contains_key(&violation.kind) {
            continue;
        }
        let (small, found) = shrink(&case, &violation.kind);
        order.push(violation.kind.clone());
        failures.insert(violation.kind.clone(), (seed, small, found));
    }
    let report: Vec<String> = order
        .iter()
        .map(|kind| {
            let (seed, case, violation) = &failures[kind];
            format!(
                "{kind} (seed {seed}): {}\n  tracks: {}\n  setup: {:?}\n  edits: {:?}",
                violation.detail, case.tracks, case.setup, case.ops
            )
        })
        .collect();
    assert!(report.is_empty(), "\n{}", report.join("\n\n"));
}

/// Cases that long runs found, shrunk: each broke an invariant before its fix.
#[test]
fn cases_found_by_long_runs_keep_the_invariants() {
    use Op::*;
    let recording = |track, start, len, mic_file, system, webcam| Setup::Recording {
        track,
        start,
        len,
        mic_file,
        system,
        combined: false,
        webcam,
    };
    let cases = [
        (
            // Speed of Range dropped a clip shorter than a clip may be before a webcam
            // on a magnetic track, which packed (seed 58805).
            "speed of range on a packed magnetic webcam track",
            Case {
                tracks: 1,
                setup: vec![
                    recording(0, 33, 34, false, true, Some(3)),
                    recording(0, 82, 128, false, true, None),
                    recording(0, 210, 44, false, true, Some(0)),
                    Setup::Color {
                        track: 5,
                        start: 372,
                        len: 54,
                    },
                    Setup::Music {
                        track: 5,
                        start: 232,
                        len: 53,
                        source_in: 45,
                    },
                    Setup::Magnetic(3),
                ],
                ops: vec![
                    Extend(56, Edge::End, Time(399_839_997)),
                    CopyPaste(vec![49, 9], Time(7_667_520_000), 6),
                    Freeze(Time(1_505_280_000), Time(47_040_001)),
                    Trim(29, Edge::Start, Time(7_032_480_000)),
                    Undo,
                    SpeedRange(
                        Time(92_000_016),
                        Time(2_161_760_017),
                        Speed::from_ppm(8_000_000),
                    ),
                ],
            },
        ),
        (
            // Ungrouping a retimed group made a nested group read past its content, which
            // loading trims (seed 198514).
            "ungrouping a retimed group, then saving",
            Case {
                tracks: 3,
                setup: vec![Setup::Color {
                    track: 0,
                    start: 127,
                    len: 13,
                }],
                ops: vec![
                    CopyPaste(vec![53], Time(3_433_920_000), 3),
                    Ripple(vec![1]),
                    Group(vec![54], true),
                    CopyPaste(vec![39], Time(6_292_231_295), 1),
                    Ripple(vec![37, 31]),
                    Insert(3, Time(2_257_920_000), Time(1_176_000_003)),
                    Group(vec![1], true),
                    CopyPaste(vec![1], Time(2_845_920_000), 5),
                    Group(vec![52, 20], true),
                    Retime(23, Edge::End, Time(2_963_520_000)),
                    Ungroup(43),
                    SaveLoad,
                ],
            },
        ),
        (
            // The same with a recording inside the groups.
            "ungrouping a retimed group holding a recording, then saving",
            Case {
                tracks: 1,
                setup: vec![recording(0, 166, 77, true, false, Some(0))],
                ops: vec![
                    CopyPaste(vec![42], Time(10_513_440_000), 3),
                    Link(49, 50),
                    Group(vec![53], true),
                    Hold(5, Edge::End, Time(1_293_600_001)),
                    Group(vec![32, 4, 61], true),
                    Retime(27, Edge::End, Time(6_750_240_000)),
                    Ungroup(60),
                    SaveLoad,
                ],
            },
        ),
        (
            // Speed of Range slowed down two ticks of a group at its start, still too
            // short to be a clip: the group played on in their place past its content,
            // which loading trims (seed 34386, against a first version of the fix that
            // keeps such pieces for mapping).
            "speed of range over the last ticks of a group, then saving",
            Case {
                tracks: 1,
                setup: vec![Setup::Recording {
                    track: 0,
                    start: 20,
                    len: 120,
                    mic_file: false,
                    system: true,
                    combined: true,
                    webcam: Some(0),
                }],
                ops: vec![
                    CopyRange(
                        Time(1_270_080_000),
                        Time(1_740_480_001),
                        Time(2_234_400_001),
                        2,
                    ),
                    Group(vec![34], true),
                    SpeedRange(
                        Time(2_704_800_000),
                        Time(3_316_320_001),
                        Speed::from_ppm(500_000),
                    ),
                    SaveLoad,
                ],
            },
        ),
    ];
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|(what, case)| {
            let (index, violation) = run(case)?;
            Some(format!("{what}: edit {index}: {violation:?}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "
{}",
        failures.join(
            "
"
        )
    );
}
