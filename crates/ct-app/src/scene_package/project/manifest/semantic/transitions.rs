//! Transitions of a video track (spec 9.7, SEM-014) and their feature (SEM-024).

use super::{Flicks, Items, Rules, array, child, length, optional_time, speed, string, time};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The feature a transition type of version 1.0 needs; `None` for the core fade.
/// A type this version does not know has no entry.
fn feature(kind: &str) -> Option<Option<&'static str>> {
    match kind {
        "fadeThroughBlack" => Some(None),
        "crossfade" => Some(Some("transitions.dissolve")),
        "slide" | "wipe" | "iris" => Some(Some("transitions.motion")),
        "clockWipe" => Some(Some("transitions.clockWipe")),
        _ => None,
    }
}

impl<'a> Rules<'a, '_> {
    /// `items` holds the items of this track and of the tracks before it.
    pub(super) fn transitions(
        &mut self,
        track: &'a Value,
        index: usize,
        at: &str,
        items: &Items<'a>,
        frame: Flicks,
    ) {
        let (mut incoming, mut outgoing) = (BTreeSet::new(), BTreeSet::new());
        // What each item's transitions occupy of it: `(start, end, pointer)`.
        let mut occupied = BTreeMap::<&str, Vec<(Flicks, Flicks, String)>>::new();
        for (i, transition) in array(&track["transitions"]).iter().enumerate() {
            let at = format!("{at}/transitions/{i}");
            self.id("transitions", string(transition, "id"), &at);
            let kind = string(transition, "type");
            let known = feature(kind);
            match known {
                None => {
                    self.extensible(&at, "Unknown transition type; it falls back to a hard cut.")
                }
                Some(Some(feature)) => {
                    self.used.insert(feature);
                }
                Some(None) => {}
            }
            let own = |member: &str| {
                items
                    .get(string(transition, member))
                    .filter(|(track, _)| *track == index)
                    .map(|(_, item)| *item)
            };
            let Some(from) = own("fromItem") else {
                self.fail(
                    "SEM-014",
                    &child(&at, "fromItem"),
                    "Not an item of this track.",
                );
                continue;
            };
            let Some(to) = own("toItem") else {
                self.fail(
                    "SEM-014",
                    &child(&at, "toItem"),
                    "Not an item of this track.",
                );
                continue;
            };
            if !outgoing.insert(string(from, "id")) {
                self.fail("SEM-014", &at, "An item has one outgoing transition.");
            }
            if !incoming.insert(string(to, "id")) {
                self.fail("SEM-014", &at, "An item has one incoming transition.");
            }
            let cut = time(from, "start") + time(from, "duration");
            if cut != time(to, "start") {
                self.fail("SEM-014", &at, "fromItem does not end where toItem starts.");
                continue;
            }
            if known.is_none() {
                continue;
            }
            let mut occupy = |item: &'a Value, start, end| {
                let ranges = occupied.entry(string(item, "id")).or_default();
                ranges.push((start, end, at.clone()));
            };
            if kind == "fadeThroughBlack" {
                let fade_out = time(transition, "outDuration");
                let fade_in = time(transition, "inDuration");
                occupy(from, cut - fade_out, cut);
                occupy(to, cut, cut + fade_in);
                if fade_out % frame != 0 || fade_in % frame != 0 {
                    self.fail("SEM-014", &at, "Fade halves are not whole frames.");
                }
                if fade_out > time(from, "duration") {
                    self.fail("SEM-014", &at, "outDuration exceeds fromItem.");
                }
                if fade_in > time(to, "duration") {
                    self.fail("SEM-014", &at, "inDuration exceeds toItem.");
                }
                continue;
            }
            let duration = time(transition, "duration");
            occupy(from, cut - duration, cut);
            if duration % frame != 0 {
                self.fail("SEM-014", &at, "Transition is not whole frames.");
            }
            if duration > time(from, "duration") {
                self.fail("SEM-014", &at, "Transition exceeds fromItem.");
            }
            if string(transition, "mode") == "preroll"
                && let Some(source) = self.media.get(string(to, "mediaId")).copied()
                && let Some(length) = length(source)
            {
                // The incoming item is evaluated for `duration` before its start.
                let (num, den) = speed(to);
                let source_in = optional_time(to, "sourceIn").unwrap_or(0) * den;
                if to["playback"]["reverse"] == true {
                    if source_in + (time(to, "duration") + duration) * num > length * den {
                        self.fail(
                            "SEM-014",
                            &at,
                            "Pre-roll needs source after a reverse item.",
                        );
                    }
                } else if source_in < duration * num {
                    self.fail("SEM-014", &at, "Pre-roll needs source before sourceIn.");
                }
            }
        }
        for ranges in occupied.values_mut() {
            ranges.sort_by_key(|range| range.0);
            for pair in ranges.windows(2) {
                if pair[1].0 < pair[0].1 {
                    self.fail("SEM-014", &pair[1].2, "Transitions of one item overlap.");
                }
            }
        }
    }
}
