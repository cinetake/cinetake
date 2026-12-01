//! Cue timing transformations shared by timeline edits.

use super::*;
use crate::Track;

mod fade;
mod follow;

impl CaptionTrack {
    pub fn split_at(&mut self, at: Time) {
        let mut ids = CaptionIds::new(&self.cues);
        let mut tails = Vec::new();
        for cue in &mut self.cues {
            if cue.start < at && at < cue.end {
                let mut tail = cue.clone();
                tail.id = ids.fresh();
                for fade in tail.visual_curves_mut() {
                    fade.shift(cue.start - at);
                }
                tail.start = at;
                cue.end = at;
                tails.push(tail);
            }
        }
        self.cues.extend(tails);
        self.sort();
    }

    /// The monotone map also receives retained keys outside the visible cue.
    pub fn map_times(&mut self, map: impl Fn(Time) -> Time) {
        self.map_times_with_breaks(map, &[]);
    }

    /// Explicit clock boundaries preserve the slope of a piecewise time map.
    pub(crate) fn map_times_with_breaks(&mut self, map: impl Fn(Time) -> Time, breaks: &[Time]) {
        for cue in &mut self.cues {
            let start = map(cue.start).max(Time::ZERO);
            let end = map(cue.end).max(start + Time::from_millis(1));
            cue.fade = fade::mapped(cue, start, &map, breaks);
            cue.typewriter = cue.mapped_typewriter(start, &map, breaks);
            cue.slide_in = cue.mapped_slide_in(start, &map, breaks);
            cue.motion = cue.mapped_motion(start, &map, breaks);
            cue.start = start;
            cue.end = end;
        }
        self.sort();
    }

    /// Remove a range from captions, preserving text on either surviving side.
    pub fn delete_range(&mut self, start: Time, end: Time, ripple: bool) {
        let mut next = Vec::new();
        let mut ids = CaptionIds::new(&self.cues);
        for cue in &self.cues {
            if cue.end <= start {
                next.push(cue.clone());
            } else if cue.start >= end {
                let mut cue = cue.clone();
                if ripple {
                    cue.start -= end - start;
                    cue.end -= end - start;
                }
                next.push(cue);
            } else {
                if cue.start < start {
                    let mut left = cue.clone();
                    left.end = start;
                    if ripple && cue.end > end {
                        left.end = cue.end - (end - start);
                        for fade in left.visual_curves_mut() {
                            fade::remove(fade, start - cue.start, end - cue.start);
                        }
                    }
                    next.push(left);
                }
                if cue.end > end && (!ripple || cue.start >= start) {
                    let mut right = cue.clone();
                    right.id = ids.fresh();
                    right.start = if ripple { start } else { end };
                    for fade in right.visual_curves_mut() {
                        fade.shift(cue.start - end);
                    }
                    if ripple {
                        right.end -= end - start;
                    }
                    next.push(right);
                }
            }
        }
        self.cues = next;
        self.sort();
    }

    /// Insert or remove time, holding a caption that spans an inserted still.
    pub fn shift_from(&mut self, at: Time, delta: Time) {
        if delta < Time::ZERO {
            self.delete_range(at + delta, at, true);
        } else {
            for cue in &mut self.cues {
                if cue.start < at && at < cue.end {
                    let local = at - cue.start;
                    let latest = Time(i64::MAX - cue.start.ticks());
                    for fade in cue.visual_curves_mut() {
                        fade::insert(fade, local, delta, latest);
                    }
                } else if cue.start >= at {
                    cue.start += delta;
                    let latest = Time(i64::MAX - cue.start.ticks());
                    for fade in cue.visual_curves_mut() {
                        fade.map_times(|time| time.min(latest));
                    }
                }
                if cue.end > at {
                    cue.end += delta;
                }
            }
            self.sort();
        }
    }
}

impl Caption {
    pub fn visual_curves_mut(&mut self) -> impl Iterator<Item = &mut CaptionFade> {
        self.fade
            .iter_mut()
            .chain(self.typewriter.iter_mut().map(|effect| &mut effect.reveal))
            .chain(self.slide_in.iter_mut().map(|effect| &mut effect.progress))
            .chain(self.motion.iter_mut().map(|effect| &mut effect.progress))
    }

    fn mapped_typewriter(
        &self,
        new_start: Time,
        map: impl Fn(Time) -> Time,
        breaks: &[Time],
    ) -> Option<CaptionTypewriter> {
        fade::mapped_curve(
            self.typewriter.as_ref().map(|effect| &effect.reveal),
            self.start,
            new_start,
            map,
            breaks,
        )
        .map(|reveal| CaptionTypewriter { reveal })
    }

    fn mapped_slide_in(
        &self,
        new_start: Time,
        map: impl Fn(Time) -> Time,
        breaks: &[Time],
    ) -> Option<CaptionSlideIn> {
        fade::mapped_curve(
            self.slide_in.as_ref().map(|effect| &effect.progress),
            self.start,
            new_start,
            map,
            breaks,
        )
        .map(|progress| CaptionSlideIn { progress })
    }

    fn mapped_motion(
        &self,
        new_start: Time,
        map: impl Fn(Time) -> Time,
        breaks: &[Time],
    ) -> Option<CaptionMotion> {
        let motion = self.motion.as_ref()?;
        fade::mapped_curve(Some(&motion.progress), self.start, new_start, map, breaks).map(
            |progress| CaptionMotion {
                style: motion.style,
                progress,
            },
        )
    }

    /// Clip a visible source window without restarting visual curves.
    pub(crate) fn map_window(&mut self, from: Time, to: Time, map: impl Fn(Time) -> Time) {
        let start = map(self.start.max(from));
        let end = map(self.end.min(to));
        self.fade = fade::mapped(self, start, &map, &[]);
        self.typewriter = self.mapped_typewriter(start, &map, &[]);
        self.slide_in = self.mapped_slide_in(start, &map, &[]);
        self.motion = self.mapped_motion(start, map, &[]);
        self.start = start;
        self.end = end;
    }
}

#[cfg(test)]
mod fade_tests;
#[cfg(test)]
mod typewriter_tests;
