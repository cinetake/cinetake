//! Items of video and audio tracks: grids, source ranges, playback and keyframes.

use super::{
    Flicks, MAX_SAFE, Rules, array, child, length, optional_time, speed, string, time, uint,
};
use crate::scene_package::reader::semantic::gcd;
use serde_json::Value;

/// Slack of the reference's binary64 comparison of a source rectangle (SEM-012).
const EPSILON: f64 = 1e-6;

impl<'a> Rules<'a, '_> {
    pub(super) fn visual_item(&mut self, item: &'a Value, at: &str, frame: Flicks) {
        let start = time(item, "start");
        let duration = time(item, "duration");
        if start % frame != 0 || (start + duration) % frame != 0 {
            self.fail("SEM-008", at, "Visual item is off the canvas frame grid.");
        }
        let medium = self.medium(
            string(item, "mediaId"),
            &child(at, "mediaId"),
            &["video", "image", "imageSequence"],
        );
        if medium.is_some_and(|medium| string(medium, "kind") == "imageSequence") {
            self.used.insert("imageSequences");
        }
        if item.get("rect").is_some()
            || item.get("rotation").is_some()
            || item
                .get("mask")
                .is_some_and(|mask| string(mask, "type") != "none")
        {
            self.used.insert("overlays");
        }
        for member in ["sourceRect", "opacity", "rect", "rotation"] {
            if let Some(value) = item.get(member) {
                self.keyframes(value, duration, &child(at, member));
            }
        }
        let Some(medium) = medium else {
            return;
        };
        if string(medium, "kind") == "image" {
            if item.get("sourceIn").is_some() {
                self.fail(
                    "SEM-009",
                    &child(at, "sourceIn"),
                    "A still has no source time.",
                );
            }
            if item.get("playback").is_some() {
                self.fail(
                    "SEM-010",
                    &child(at, "playback"),
                    "A still has no playback options.",
                );
            }
        } else {
            self.playback(item, medium, at, duration);
        }
        if let Some(rect) = item.get("sourceRect") {
            let (width, height) = (uint(medium, "width") as f64, uint(medium, "height") as f64);
            let outside = |rect: &Value| {
                let side = |name: &str| rect[name].as_f64().expect("schema rectangle");
                side("x") < -EPSILON
                    || side("y") < -EPSILON
                    || side("x") + side("w") > width + EPSILON
                    || side("y") + side("h") > height + EPSILON
            };
            let any_outside = match rect {
                Value::Array(keyframes) => keyframes.iter().any(|key| outside(&key["value"])),
                constant => outside(constant),
            };
            if any_outside {
                self.fail(
                    "SEM-012",
                    &child(at, "sourceRect"),
                    "Source rectangle leaves the picture.",
                );
            }
        }
    }

    /// SEM-009, SEM-010 and SEM-007 for a time-based visual item.
    fn playback(&mut self, item: &Value, medium: &Value, at: &str, duration: Flicks) {
        let playback = item.get("playback");
        let flag = |name: &str| playback.is_some_and(|playback| playback[name] == true);
        if let Some(speed) = playback.and_then(|playback| playback.get("speed")) {
            let at = format!("{at}/playback/speed");
            let (num, den) = (uint(speed, "num"), uint(speed, "den"));
            if gcd(num, den) != 1 {
                self.fail("SEM-010", &at, "Speed is not a reduced fraction.");
            }
            if num * 100 < den || num > den * 100 {
                self.fail("SEM-010", &at, "Speed lies outside 1/100 to 100.");
            }
            if num != den {
                // Whole multiples of 1/1,000,000 between 1/10 and 10 (Appendix B).
                if (num * 1_000_000).is_multiple_of(den) && num * 10 >= den && num <= den * 10 {
                    self.micro_speed = true;
                } else {
                    self.general_speed = true;
                }
            }
        }
        if flag("reverse") {
            self.used.insert("playback.reverse");
        }
        let hold = flag("holdLastFrame");
        if hold {
            self.used.insert("playback.hold");
        }
        let Some(length) = length(medium) else {
            return;
        };
        let (num, den) = speed(item);
        let source_in = optional_time(item, "sourceIn").unwrap_or(0);
        if source_in >= length {
            self.fail(
                "SEM-009",
                &child(at, "sourceIn"),
                "sourceIn lies outside the source.",
            );
        }
        // The end of the used range, scaled by the speed's denominator.
        let used_end = source_in * den + duration * num;
        if !hold && used_end > length * den {
            self.fail("SEM-009", at, "The used source range exceeds the source.");
        }
        if used_end > Flicks::from(MAX_SAFE) * den {
            self.fail("SEM-007", at, "Source time exceeds the Time range.");
        }
    }

    pub(super) fn audio_item(&mut self, item: &'a Value, at: &str, sample: Flicks) {
        let start = time(item, "start");
        let duration = time(item, "duration");
        if start % sample != 0 || (start + duration) % sample != 0 {
            self.fail("SEM-008", at, "Audio item is off the output sample grid.");
        }
        let fade = |name| optional_time(item, name).unwrap_or(0);
        if fade("fadeIn") + fade("fadeOut") > duration {
            self.fail("SEM-015", at, "Fades are longer than the item.");
        }
        if let Some(gain) = item.get("gainDb").filter(|gain| gain.is_array()) {
            self.used.insert("audioMix");
            self.keyframes(gain, duration, &child(at, "gainDb"));
        }
        let Some(medium) = self.medium(
            string(item, "mediaId"),
            &child(at, "mediaId"),
            &["audio", "video"],
        ) else {
            return;
        };
        let stream = item.get("audioStream").and_then(Value::as_u64);
        if string(medium, "kind") == "video" {
            match stream {
                None => self.fail(
                    "SEM-015",
                    at,
                    "An item on a video medium names audioStream.",
                ),
                Some(stream) if stream >= array(&medium["audioStreams"]).len() as u64 => {
                    self.fail(
                        "SEM-015",
                        &child(at, "audioStream"),
                        "Audio stream is absent.",
                    );
                }
                Some(_) => {}
            }
        } else if stream.is_some_and(|stream| stream != 0) {
            self.fail(
                "SEM-015",
                &child(at, "audioStream"),
                "An audio medium has stream 0 only.",
            );
        }
        let source_in = optional_time(item, "sourceIn").unwrap_or(0);
        let length = time(medium, "duration");
        if source_in >= length {
            self.fail(
                "SEM-009",
                &child(at, "sourceIn"),
                "sourceIn lies outside the source.",
            );
        }
        if source_in + duration > length {
            self.fail("SEM-009", at, "The used source range exceeds the source.");
        }
    }

    /// SEM-011: keyframe times ascend strictly inside the item, and every keyframe
    /// but the last names the easing of the segment it starts.
    pub(super) fn keyframes(&mut self, value: &Value, duration: Flicks, at: &str) {
        let Some(keyframes) = value.as_array() else {
            return;
        };
        let mut previous = -1;
        for (i, keyframe) in keyframes.iter().enumerate() {
            let at = format!("{at}/{i}");
            let t = time(keyframe, "t");
            if t <= previous {
                self.fail("SEM-011", &child(&at, "t"), "Keyframe times do not ascend.");
            }
            if t > duration {
                self.fail("SEM-011", &child(&at, "t"), "Keyframe lies after the item.");
            }
            if i + 1 < keyframes.len() && keyframe.get("easing").is_none() {
                self.fail(
                    "SEM-011",
                    &at,
                    "Only the last keyframe may omit its easing.",
                );
            }
            previous = t;
        }
    }
}
