//! Editable keystroke annotations generated from a recording's opt-in input log.

use crate::annotation::{ShapeKind, TextBlock};
use crate::cursor::KeyPress;
use crate::{Annotation, Clip, ClipSource, Time};

#[derive(Debug, Clone, Copy)]
pub struct CalloutOptions {
    /// Keys within this window from the first key form one combination. A bounded
    /// window prevents a long burst of typing becoming one unreadable callout.
    pub combine_window: Time,
    /// Time a combination remains visible after its last key.
    pub display_duration: Time,
}

impl Default for CalloutOptions {
    fn default() -> Self {
        Self {
            combine_window: Time::from_millis(180),
            display_duration: Time::from_millis(1500),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyCallout {
    pub start: Time,
    pub end: Time,
    pub text: String,
}

/// Sorts input records, ignores empty records, combines close keys and suppresses
/// repeated modifiers/auto-repeat inside a combination. Display spans never overlap.
pub fn group_keys(keys: &[KeyPress], options: CalloutOptions) -> Vec<KeyCallout> {
    let window = options.combine_window.max(Time::ZERO);
    let display = options.display_duration.max(Time::from_millis(1));
    let mut ordered: Vec<&KeyPress> = keys
        .iter()
        .filter(|key| !key.keys.trim().is_empty())
        .collect();
    ordered.sort_by_key(|key| key.t);
    let mut groups: Vec<KeyCallout> = Vec::new();
    let mut tokens: Vec<String> = Vec::new();
    for key in ordered {
        let joins = groups.last().is_some_and(|g| key.t - g.start <= window);
        if !joins {
            if let Some(previous) = groups.last_mut() {
                previous.end = previous.end.min(key.t);
            }
            groups.push(KeyCallout {
                start: key.t,
                end: key.t + display,
                text: String::new(),
            });
            tokens.clear();
        }
        for token in key
            .keys
            .split('+')
            .map(str::trim)
            .filter(|token| !token.is_empty())
        {
            if !tokens.iter().any(|old| old.eq_ignore_ascii_case(token)) {
                tokens.push(token.to_owned());
            }
        }
        // The recorder may name the physical plus key literally, e.g. "Ctrl++".
        if key.keys.trim_end().ends_with('+') && !tokens.iter().any(|token| token == "+") {
            tokens.push("+".into());
        }
        let group = groups.last_mut().expect("group added above");
        group.text = tokens.join(" + ");
        group.end = key.t + display;
    }
    groups.retain(|group| !group.text.is_empty());
    groups
}

/// Maps only the selected source interval to timeline time, accounting for trim and
/// speed. Each result is an ordinary text annotation, editable with existing tools.
pub fn keystroke_clips(
    source: &Clip,
    keys: &[KeyPress],
    options: CalloutOptions,
    canvas: [u32; 2],
) -> Vec<Clip> {
    if source.is_still() {
        return Vec::new();
    }
    let visible: Vec<KeyPress> = keys
        .iter()
        .filter(|key| key.t >= source.source_in && key.t < source.source_out())
        .filter_map(|key| {
            source.timeline_time(key.t).map(|t| KeyPress {
                t,
                keys: key.keys.clone(),
            })
        })
        .collect();
    group_keys(&visible, options)
        .into_iter()
        .filter_map(|group| {
            let end = group.end.min(source.end());
            if end <= group.start {
                return None;
            }
            let mut annotation = Annotation::shape(ShapeKind::RoundedRectangle, [24, 24, 28, 235]);
            annotation.size = [
                (canvas[0] as f32 * 0.5).max(160.0),
                (canvas[1] as f32 * 0.12).max(48.0),
            ];
            annotation.text = Some(TextBlock {
                text: group.text,
                color: [255; 4],
                size: (canvas[1] as f32 * 0.045).max(16.0),
                padding: 12.0,
                ..TextBlock::default()
            });
            let mut clip = Clip::new(
                group.start,
                end - group.start,
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            );
            clip.transform.position.value[1] = canvas[1] as f32 * 0.35;
            Some(clip)
        })
        .collect()
}
