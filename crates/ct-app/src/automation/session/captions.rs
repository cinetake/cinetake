//! Accepted current focused caption lane only; no drafts, source records or I/O.
use super::*;

#[path = "captions/font.rs"]
mod font;

#[path = "captions/typography.rs"]
mod typography;

impl Session {
    pub(super) fn inspect_captions(
        &self,
        app: &EditorApp,
        offset: u64,
        limit: u32,
    ) -> CaptionInspection {
        let lane = &app.project().timeline.captions;
        let count = lane.cues.len() as u64;
        // Borrow just the requested suffix; never clone a Project or unrelated cues.
        let slice = usize::try_from(offset)
            .ok()
            .and_then(|start| lane.cues.get(start..))
            .unwrap_or(&[]);
        let captions: Vec<_> = slice
            .iter()
            .take(limit as usize)
            .map(|cue| {
                let (text, text_truncated) = bounded_text(&cue.text);
                let (fade, typewriter) = effects(cue);
                CaptionInfo {
                    id: U64(cue.id.0),
                    start: I64(cue.start.ticks()),
                    end: I64(cue.end.ticks()),
                    text,
                    text_truncated,
                    has_fade: cue.fade.is_some(),
                    has_typewriter: cue.typewriter.is_some(),
                    fade: Some(fade),
                    typewriter: Some(typewriter),
                    alignment: Some(cue.style.text.align.into()),
                    typography: Some(typography::observe(cue)),
                    font: Some(font::observe(cue)),
                    emphasis: Some(CaptionEmphasis {
                        bold: cue.style.text.bold,
                        italic: cue.style.text.italic,
                    }),
                    colors: Some(CaptionColorsInfo {
                        foreground: cue.style.text.color,
                        background: cue
                            .style
                            .background
                            .map_or(CaptionBackground::None, CaptionBackground::Rgba),
                    }),
                }
            })
            .collect();
        let next_offset = offset
            .checked_add(captions.len() as u64)
            .filter(|&next| next < count)
            .map(U64);
        CaptionInspection {
            document: self.document_ref(app),
            count: U64(count),
            scope_locked: app.is_focused_scope_locked(),
            captions,
            next_offset,
        }
    }
}

fn effects(cue: &ct_model::captions::Caption) -> (CaptionFadeInfo, CaptionTypewriterInfo) {
    let span = cue
        .end
        .ticks()
        .checked_sub(cue.start.ticks())
        .filter(|span| *span > 0)
        .map(ct_model::Time);
    // Exact recognizers inspect at most four/two keys. Long or phase-preserved
    // curves return Custom without cloning/scanning their whole authored data.
    let fade = match &cue.fade {
        None => CaptionFadeInfo::None,
        Some(fade) => span.and_then(|span| fade.durations(span)).map_or(
            CaptionFadeInfo::Custom,
            |(entry, exit)| CaptionFadeInfo::Canonical {
                entry: I64(entry.ticks()),
                exit: I64(exit.ticks()),
            },
        ),
    };
    let typewriter = match &cue.typewriter {
        None => CaptionTypewriterInfo::None,
        Some(effect) => span.and_then(|span| effect.reveal_duration(span)).map_or(
            CaptionTypewriterInfo::Custom,
            |duration| CaptionTypewriterInfo::Canonical {
                duration: I64(duration.ticks()),
            },
        ),
    };
    (fade, typewriter)
}

#[cfg(test)]
#[path = "captions/tests.rs"]
mod tests;
