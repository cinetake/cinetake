//! Cues with their words, the caption style, chapters and source transcripts
//! (spec 9.9 to 9.11, SEM-016, SEM-017, SEM-030).

use super::{Flicks, Rules, array, child, length, optional_time, string, time, uint};
use serde_json::Value;

const BACKGROUNDS: [&str; 4] = ["none", "perLine", "block", "bar"];
const EMPHASES: [&str; 5] = ["none", "color", "pill", "underline", "pop"];

impl<'a> Rules<'a, '_> {
    /// Cues lie in `[0, upper]`, sorted by start. Those of a caption track do not
    /// overlap; those of a source transcript may (several speakers).
    pub(super) fn cues(&mut self, cues: &'a [Value], upper: Flicks, at: &str, may_overlap: bool) {
        let (mut previous_end, mut previous_start) = (-1, -1);
        for (i, cue) in cues.iter().enumerate() {
            let at = format!("{at}/{i}");
            if let Some(id) = cue["id"].as_str() {
                self.id("cues", id, &at);
            }
            let (start, end) = (time(cue, "start"), time(cue, "end"));
            if end <= start {
                self.fail("SEM-016", &at, "Cue does not end after it starts.");
            }
            if start < previous_start {
                self.fail("SEM-016", &at, "Cues are not sorted by start.");
            }
            if start < previous_end && !may_overlap {
                self.fail("SEM-016", &at, "Cues of one track overlap.");
            }
            if end > upper {
                self.fail("SEM-016", &at, "Cue lies outside its time range.");
            }
            previous_end = previous_end.max(end);
            previous_start = start;
            self.words(cue, start, end, &at);
        }
    }

    /// Words address the cue text by UTF-8 byte ranges (spec 9.10).
    fn words(&mut self, cue: &'a Value, cue_start: Flicks, cue_end: Flicks, at: &str) {
        let text = string(cue, "text").as_bytes();
        let boundary = |at: usize| at == text.len() || text[at] & 0xc0 != 0x80;
        let mut previous_to = 0;
        for (i, word) in array(&cue["words"]).iter().enumerate() {
            let at = format!("{at}/words/{i}");
            if let Some(id) = word["id"].as_str() {
                self.id("words", id, &at);
            }
            // The schema bounds both ends by 65,536.
            let bound = |i: usize| word["bytes"][i].as_u64().expect("schema byte range") as usize;
            let (from, to) = (bound(0), bound(1));
            if from >= to || to > text.len() {
                self.fail(
                    "SEM-016",
                    &at,
                    "Byte range is empty or outside the cue text.",
                );
                continue;
            }
            if !boundary(from) || !boundary(to) {
                self.fail("SEM-016", &at, "Byte range splits a UTF-8 code point.");
            }
            if from < previous_to {
                self.fail("SEM-016", &at, "Byte ranges do not ascend or overlap.");
            }
            previous_to = to;
            if word["text"]
                .as_str()
                .is_some_and(|own| own.as_bytes() != &text[from..to])
            {
                self.fail(
                    "SEM-016",
                    &at,
                    "Word text differs from the addressed cue text.",
                );
            }
            if let Some(start) = optional_time(word, "start") {
                let end = time(word, "end");
                if end <= start {
                    self.fail("SEM-016", &at, "A timed word needs a positive interval.");
                }
                if start < cue_start || end > cue_end {
                    self.fail("SEM-016", &at, "Word interval lies outside its cue.");
                }
            } else if optional_time(word, "at")
                .is_some_and(|point| point < cue_start || point >= cue_end)
            {
                self.fail("SEM-016", &at, "Word point lies outside its cue.");
            }
        }
    }

    pub(super) fn caption_style(&mut self, track: &'a Value, at: &str) {
        let style = &track["style"];
        let at = child(at, "style");
        if let Some(font) = style["fontMediaId"].as_str() {
            self.used.insert("captionStyles.font");
            self.medium(font, &child(&at, "fontMediaId"), &["font"]);
        }
        if let Some(background) = style.get("background") {
            let kind = string(background, "type");
            if !BACKGROUNDS.contains(&kind) {
                self.extensible(&at, "Unknown caption background; it falls back to none.");
            } else if kind != "none" {
                self.used.insert("captionStyles.background");
            }
        }
        if style.get("shadowOpacity").is_some() {
            self.used.insert("captionStyles.background");
        }
        if let Some(emphasis) = style["wordEmphasis"].as_str() {
            if !EMPHASES.contains(&emphasis) {
                self.extensible(&at, "Unknown word emphasis; it falls back to none.");
            }
            if emphasis != "none" {
                self.used.insert("captionStyles.wordEmphasis");
                let timed = |cue: &Value| {
                    array(&cue["words"])
                        .iter()
                        .any(|word| word.get("start").is_some())
                };
                if !array(&track["cues"]).iter().all(timed) {
                    self.warn("SEM-016", &at, "Cues without timed words stay static.");
                }
            }
        }
        if style.get("highlightColor").is_some() {
            self.used.insert("captionStyles.wordEmphasis");
        }
    }

    /// SEM-017: chapter starts ascend strictly and lie before the end.
    pub(super) fn chapters(&mut self, chapters: &'a [Value], upper: Flicks) {
        let mut previous = -1;
        for (i, chapter) in chapters.iter().enumerate() {
            let at = format!("/timeline/chapters/{i}");
            self.id("chapters", string(chapter, "id"), &at);
            let start = time(chapter, "start");
            if start <= previous {
                self.fail("SEM-017", &at, "Chapter starts do not ascend.");
            }
            if start >= upper {
                self.fail("SEM-017", &at, "Chapter starts at or after the end.");
            }
            previous = start;
        }
    }

    /// A source transcript is on its medium's clock, not on the timeline.
    pub(super) fn transcript(&mut self, transcript: &'a Value, at: &str) {
        self.id("transcripts", string(transcript, "id"), at);
        let Some(medium) = self.medium(
            string(transcript, "mediaId"),
            &child(at, "mediaId"),
            &["audio", "video"],
        ) else {
            return;
        };
        let streams = match string(medium, "kind") {
            "video" => array(&medium["audioStreams"]).len() as u64,
            _ => 1,
        };
        if uint(transcript, "audioStream") >= streams {
            self.fail(
                "SEM-030",
                &child(at, "audioStream"),
                "Audio stream is absent.",
            );
        }
        let upper = length(medium).expect("audio and video media have a duration");
        self.cues(array(&transcript["cues"]), upper, &child(at, "cues"), true);
    }
}
