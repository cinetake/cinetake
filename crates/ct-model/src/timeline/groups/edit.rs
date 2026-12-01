//! Atomic grouping and conservative, appearance-preserving flattening.

use super::*;

impl Timeline {
    /// Atomically replaces an order-contiguous selection with a neutral group.
    pub fn group_clips(&mut self, ids: &[ClipId]) -> EditResult<ClipId> {
        if ids.is_empty() {
            return Err(EditError::Nothing);
        }
        self.validate().map_err(EditError::UnsupportedGroup)?;
        let selected: HashSet<_> = ids.iter().copied().collect();
        let refs: Vec<_> = selected
            .iter()
            .map(|id| self.find(*id).ok_or(EditError::NotFound))
            .collect::<EditResult<_>>()?;
        if refs.iter().any(|r| self.tracks[r.track].locked) {
            return Err(EditError::Locked);
        }
        let lowest = refs.iter().map(|r| r.track).min().unwrap();
        let highest = refs.iter().map(|r| r.track).max().unwrap();
        let start = refs
            .iter()
            .map(|r| self.tracks[r.track].clips[r.index].start)
            .min()
            .unwrap();
        let end = refs
            .iter()
            .map(|r| self.tracks[r.track].clips[r.index].end())
            .max()
            .unwrap();
        self.check_group_boundaries(&selected, lowest, highest, start, end)?;
        let camera_exempt = self.group_camera_role(&refs, start, end)?;

        let mut edited = self.clone();
        let mut child = Timeline::default();
        for track in &mut edited.tracks {
            if !track.clips.iter().any(|c| selected.contains(&c.id)) {
                continue;
            }
            let mut inside = track.clone();
            inside.camera_exempt = false;
            inside.clips.retain(|c| selected.contains(&c.id));
            for clip in &mut inside.clips {
                clip.start -= start;
            }
            track.clips.retain(|c| !selected.contains(&c.id));
            child.tracks.push(inside);
        }
        edited.captions.split_at(start);
        edited.captions.split_at(end);
        child.captions.cues = edited
            .captions
            .cues
            .iter()
            .filter(|c| c.start >= start && c.end <= end)
            .cloned()
            .collect();
        edited
            .captions
            .cues
            .retain(|c| !(c.start >= start && c.end <= end));
        child
            .captions
            .map_times(|t| Time(t.ticks().saturating_sub(start.ticks())));
        // Markers stay on the parent clock: chapter positions are unchanged.
        child.retain_local_audio_sources();
        child.validate().map_err(EditError::UnsupportedGroup)?;
        let group_id = edited.new_clip_id();
        let mut clip = Clip::new(
            start,
            end - start,
            ClipSource::Group(Box::new(Group::new(child))),
            Time::ZERO,
            Some(end - start),
        );
        clip.id = group_id;
        let mut track = Track::new(TrackId(edited.next_id()));
        track.camera_exempt = camera_exempt;
        track.clips.push(clip);
        edited.tracks.insert(lowest, track);
        edited.validate().map_err(EditError::UnsupportedGroup)?;
        *self = edited;
        Ok(group_id)
    }

    pub(super) fn check_group_boundaries(
        &self,
        selected: &HashSet<ClipId>,
        lowest: usize,
        highest: usize,
        start: Time,
        end: Time,
    ) -> EditResult<()> {
        let chosen_groups: HashSet<_> = self
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .filter(|c| selected.contains(&c.id))
            .filter_map(|c| c.sync_group)
            .collect();
        let chosen_tracks: HashSet<_> = self
            .tracks
            .iter()
            .filter(|t| t.clips.iter().any(|c| selected.contains(&c.id)))
            .map(|t| t.id)
            .collect();
        let edit_links: HashSet<_> = self
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .filter(|c| selected.contains(&c.id))
            .filter_map(|c| c.edit_link)
            .collect();
        let has_captions = self
            .captions
            .cues
            .iter()
            .any(|c| c.start < end && c.end > start);
        let ducking = self.tracks.iter().any(|t| t.ducking.is_some());
        for (index, track) in self.tracks.iter().enumerate() {
            for clip in &track.clips {
                let inside = selected.contains(&clip.id);
                if !inside
                    && clip
                        .edit_link
                        .is_some_and(|link| edit_links.contains(&link))
                {
                    return Err(unsupported("linked partners must be selected together"));
                }
                // Every member of a sync group, also on a locked track.
                if !inside && clip.sync_group.is_some_and(|g| chosen_groups.contains(&g)) {
                    return Err(unsupported("linked partners must be selected together"));
                }
                if !inside && clip.overlaps(start, end) {
                    if (lowest..=highest).contains(&index) {
                        return Err(unsupported(
                            "unselected clips interleave the selected layers",
                        ));
                    }
                    if has_captions && index > lowest && clip.source.has_video() && !track.hidden {
                        return Err(unsupported("captions would move below an unselected layer"));
                    }
                    if ducking && clip.source.has_audio() && !track.muted {
                        return Err(unsupported("ducking crosses the group boundary"));
                    }
                }
                if let Some(matte) = clip.effects.matte
                    && let MatteSource::Track(source) = matte.source
                {
                    let source_selected = chosen_tracks.contains(&source);
                    if inside != source_selected {
                        return Err(unsupported(
                            "track mattes must stay in the same timeline as their source",
                        ));
                    }
                    if inside
                        && self
                            .tracks
                            .iter()
                            .find(|t| t.id == source)
                            .is_some_and(|t| {
                                t.clips
                                    .iter()
                                    .any(|c| !selected.contains(&c.id) && c.overlaps(start, end))
                            })
                    {
                        return Err(unsupported(
                            "the entire active matte source must be selected",
                        ));
                    }
                }
                if inside && backdrop_dependent(clip) {
                    return Err(unsupported(
                        "a region effect depends on the parent backdrop",
                    ));
                }
            }
            for pair in track.clips.windows(2) {
                if selected.contains(&pair[0].id) != selected.contains(&pair[1].id)
                    && pair[0].end() == pair[1].start
                    && !pair[0].is_still()
                    && !pair[1].is_still()
                    && (pair[0].retimes_audio() || pair[1].retimes_audio())
                    && same_audio_source(&pair[0].source, &pair[1].source)
                {
                    return Err(unsupported(
                        "adjacent retimed audio must be selected together",
                    ));
                }
                if selected.contains(&pair[0].id) != selected.contains(&pair[1].id)
                    && pair[0].end() == pair[1].start
                    && pair[0].transitions.end.is_some()
                    && pair[1].transitions.start.is_some()
                {
                    return Err(unsupported("paired transitions must be selected together"));
                }
            }
        }
        Ok(())
    }

    /// Flattens representable groups. Composite transforms/effects and frozen groups
    /// are rejected rather than distributing them with different blending semantics.
    pub fn ungroup_clip(&mut self, id: ClipId) -> EditResult<Vec<ClipId>> {
        let r = self.find(id).ok_or(EditError::NotFound)?;
        let parent = &self.tracks[r.track];
        if parent.locked {
            return Err(EditError::Locked);
        }
        let wrapper = &parent.clips[r.index];
        let ClipSource::Group(group) = &wrapper.source else {
            return Err(EditError::Nothing);
        };
        if group.canvas.is_some() {
            return Err(unsupported(
                "a composition with its own canvas needs its group boundary",
            ));
        }
        if wrapper.is_still()
            || wrapper.link.is_some()
            || wrapper.sync_group.is_some()
            || wrapper.edit_link.is_some()
            || wrapper.transform != Transform::default()
            || !wrapper.effects.is_empty()
            || wrapper.audio != AudioProps::default()
            || !wrapper.transitions.is_empty()
            || wrapper.cursor != CursorEffects::default()
            || parent.ducking.is_some()
        {
            return Err(unsupported(
                "the group has composite effects, animation, audio processing or a frozen clock",
            ));
        }
        // A parent matte that names this track also names the flattened result;
        // spreading it over several tracks cannot preserve that reference.
        if self.tracks.iter().flat_map(|t| &t.clips).any(|c| {
            c.id != id
                && c.effects
                    .matte
                    .is_some_and(|m| m.source == MatteSource::Track(parent.id))
        }) {
            return Err(unsupported("another clip uses the group track as a matte"));
        }
        let mut child = group.timeline.clone();
        child.validate().map_err(EditError::UnsupportedGroup)?;
        if child
            .camera
            .as_ref()
            .is_some_and(|camera| !camera.is_neutral())
        {
            return Err(crate::camera::CameraError::ActiveChild.into());
        }
        let from = wrapper.source_in;
        let to = wrapper.source_out();
        let speed = wrapper.speed;
        if (from > Time::ZERO || to < child.end())
            && child
                .tracks
                .iter()
                .flat_map(|t| &t.clips)
                .any(|c| !c.transitions.is_empty())
        {
            return Err(unsupported(
                "trimming a composition with transitions requires its group boundary",
            ));
        }
        let map = |t: Time| speed.timeline_len(t).unwrap();
        let mut ids = Vec::new();
        let mut edited = self.clone();
        // Above every id here, not only above the child's.
        edited.remap_instance(&mut child);
        for track in &mut child.tracks {
            if track.ducking.is_some() && !speed.is_normal() {
                return Err(unsupported("retimed ducking requires the group mixer"));
            }
            track.hidden |= parent.hidden;
            track.camera_exempt = parent.camera_exempt;
            track.muted |= parent.muted;
            track.volume *= parent.volume;
            track.clips.retain(|c| c.overlaps(from, to));
            // Per clip, where it would end had it not stopped at the end of its media.
            let mut mapped_ends = Vec::with_capacity(track.clips.len());
            for clip in &mut track.clips {
                let start = clip.start.max(from);
                let end = clip.end().min(to);
                if (start != clip.start || end != clip.end())
                    && (!clip.transitions.is_empty()
                        || clip.audio.fade_in != Time::ZERO
                        || clip.audio.fade_out != Time::ZERO)
                {
                    return Err(unsupported(
                        "trimming through a transition or audio fade requires the group boundary",
                    ));
                }
                if !speed.is_normal()
                    && (clip.audio.effects != AudioEffects::default()
                        || clip.audio.pitch != 0.0
                        || !clip.audio.keep_pitch
                        || clip.effects.freeze.is_some()
                        || clip
                            .effects
                            .matte
                            .is_some_and(|m| matches!(m.source, MatteSource::Media(_))))
                {
                    return Err(unsupported(
                        "retimed processing requires the group boundary",
                    ));
                }
                if clip
                    .effects
                    .motion_blur
                    .is_some_and(|blur| blur.exposure > Time::ZERO)
                    && (!speed.is_normal() || start != clip.start || end != clip.end())
                {
                    return Err(unsupported(
                        "transform motion blur on a retimed or trimmed child requires its group boundary",
                    ));
                }
                let offset = start - clip.start;
                clip.source_in = clip.source_time(start);
                clip.rebase_animations(offset);
                clip.rescale_animations(Speed::NORMAL, speed);
                if !clip.can_change_speed() && !clip.is_still() {
                    for marker in &mut clip.markers {
                        marker.source_time =
                            clip.source_in + map(marker.source_time - clip.source_in);
                    }
                }
                clip.start = wrapper.start + map(start - from);
                clip.duration = map(end - from) - map(start - from);
                if clip.can_change_speed() {
                    let factor = clip.speed.factor() * speed.factor();
                    if !(Speed::MIN.factor()..=Speed::MAX.factor()).contains(&factor) {
                        return Err(EditError::SpeedOutOfRange);
                    }
                    clip.speed = Speed::from_factor(factor);
                } else if !speed.is_normal() && matches!(clip.source, ClipSource::Background(_)) {
                    return Err(unsupported("animated backgrounds require the group clock"));
                }
                // Mapped and rounded up, the end may lie a tick or two past the end of the
                // clip's media at its new speed: it stops there, as loading would stop it
                // (unless a clip follows right away, see below).
                mapped_ends.push(clip.end());
                if let Some(max) = clip.max_duration() {
                    clip.duration = clip.duration.min(max);
                }
                if clip.duration < MIN_CLIP_DURATION {
                    return Err(EditError::InvalidTime);
                }
                clip.audio.fade_in = map(clip.audio.fade_in);
                clip.audio.fade_out = map(clip.audio.fade_out);
                for transition in [&mut clip.transitions.start, &mut clip.transitions.end]
                    .into_iter()
                    .flatten()
                {
                    transition.duration = map(transition.duration);
                }
                ids.push(clip.id);
            }
            // Clips that touched still touch: a clip stopped before the one after it
            // would leave a gap there (nothing shown for a frame at that tick, a
            // cross-transition split into two fades; packing would move the next clip
            // on a magnetic track), so the group stays.
            if track
                .clips
                .windows(2)
                .zip(&mapped_ends)
                .any(|(pair, end)| pair[0].end() < *end && *end == pair[1].start)
            {
                return Err(unsupported(
                    "a retimed clip would stop at the end of its media, a gap before the next one",
                ));
            }
        }
        child.captions.cues.retain(|c| c.start < to && c.end > from);
        for cue in &mut child.captions.cues {
            cue.map_window(from, to, |time| {
                let source = i128::from(time.ticks()) - i128::from(from.ticks());
                let scaled = -(-(source * 1_000_000)).div_euclid(i128::from(speed.ppm()));
                let absolute = i128::from(wrapper.start.ticks()) + scaled;
                Time(absolute.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
            });
        }
        if parent.hidden {
            child.captions.cues.clear();
        }
        if self.camera.is_some() && !child.captions.cues.is_empty() {
            let follow = !parent.camera_exempt;
            if edited.captions.cues.is_empty() {
                edited.captions.camera_follow = follow;
            } else if edited.captions.camera_follow != follow {
                return Err(crate::camera::CameraError::CaptionOwnership.into());
            }
        }
        if child
            .tracks
            .iter()
            .any(|t| t.magnetic && t.clips.first().is_some_and(|c| c.start != Time::ZERO))
        {
            return Err(unsupported(
                "ungrouping would move a magnetic track away from its origin",
            ));
        }
        edited.tracks[r.track].clips.remove(r.index);
        edited.tracks.splice(r.track..r.track, child.tracks);
        // Captions inside a group are below later parent layers. Raising them into
        // the parent's caption lane is safe only when no visible layer overlaps.
        if !child.captions.cues.is_empty()
            && self.tracks.iter().skip(r.track + 1).any(|t| {
                !t.hidden
                    && t.clips
                        .iter()
                        .any(|c| c.overlaps(wrapper.start, wrapper.end()) && c.source.has_video())
            })
        {
            return Err(unsupported(
                "ungrouping would raise captions above an overlapping layer",
            ));
        }
        let mut cue_ids = crate::captions::CaptionIds::new(&edited.captions.cues);
        for mut cue in child.captions.cues {
            cue.id = cue_ids.fresh();
            edited.captions.cues.push(cue);
        }
        edited.captions.sort();
        for mut marker in child.markers {
            if marker.time >= from && marker.time < to {
                marker.time = wrapper.start + map(marker.time - from);
                edited.markers.push(marker);
            }
        }
        edited.markers.sort_by_key(|m| (m.time, m.id));
        // Attached wrapper markers become timeline points when their owner disappears.
        for marker in &wrapper.markers {
            if let Some(time) = wrapper.marker_time(marker.source_time) {
                edited.add_marker(time, marker.label.clone());
            }
        }
        // Members the wrapper's window dropped may leave a group of one.
        edited.settle_sync_groups();
        edited.validate().map_err(EditError::UnsupportedGroup)?;
        *self = edited;
        Ok(ids)
    }
}

fn backdrop_dependent(clip: &Clip) -> bool {
    matches!(&clip.source, ClipSource::Annotation(a) if matches!(a.kind, crate::annotation::AnnotationKind::Effect(_)))
}

fn same_audio_source(left: &ClipSource, right: &ClipSource) -> bool {
    match (left, right) {
        (
            ClipSource::Media {
                media: a,
                audio_stream: Some(x),
                ..
            },
            ClipSource::Media {
                media: b,
                audio_stream: Some(y),
                ..
            },
        ) => a == b && x == y,
        (ClipSource::Group(a), ClipSource::Group(b)) => a == b,
        _ => false,
    }
}
