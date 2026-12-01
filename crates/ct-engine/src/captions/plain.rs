//! Canonical static display cues, independent of a container subtitle codec.
use ct_model::{Project, Time};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainCue {
    pub start: Time,
    pub end: Time,
    pub text: String,
}

/// Collects plain display cues relative to a nonnegative half-open export range.
/// Invalid/empty ranges yield no cues. Metadata admission belongs to the caller.
pub fn plain_cues(project: &Project, range: (Time, Time)) -> Vec<PlainCue> {
    if range.0 < Time::ZERO || range.1 <= range.0 {
        return Vec::new();
    }
    let mut cues = Vec::new();
    crate::nested_captions::visit(project, |cue, (start, end)| {
        if start.max(range.0) < end.min(range.1) {
            cues.push(PlainCue {
                start,
                end,
                text: super::markup::display_text(&cue.text).text,
            });
        }
    });
    // Keep the legacy root-time order. Clipping first could reorder overlapping
    // cues whose unequal original starts collapse onto the export's left edge.
    cues.sort_by_key(|cue| (cue.start, cue.end));
    for cue in &mut cues {
        cue.start = cue.start.max(range.0) - range.0;
        cue.end = cue.end.min(range.1) - range.0;
    }
    cues
}
