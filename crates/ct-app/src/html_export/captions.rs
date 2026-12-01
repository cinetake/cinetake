//! Bounded static browser cues. Canvas styling and animation remain Burn In only.
use super::*;
use ct_i18n::Translator;
use ct_model::{ClipSource, Timeline};

const MAX_CUES: usize = 10_000;
const MAX_TEXT_BYTES: usize = 1024 * 1024;

/// Charge borrowed source text before canonical resolution, including hidden and
/// trimmed captions. This bounds new delivery metadata, not the captured Project.
pub(super) fn admit(timeline: &Timeline) -> Result<()> {
    fn visit(
        timeline: &Timeline,
        depth: usize,
        count: &mut usize,
        bytes: &mut usize,
    ) -> Result<()> {
        if depth > ct_model::timeline::MAX_GROUP_DEPTH {
            return Err(HtmlError::MetadataLimit);
        }
        *count = count
            .checked_add(timeline.captions.cues.len())
            .ok_or(HtmlError::MetadataLimit)?;
        if *count > MAX_CUES {
            return Err(HtmlError::MetadataLimit);
        }
        for cue in &timeline.captions.cues {
            *bytes = bytes
                .checked_add(cue.text.len())
                .ok_or(HtmlError::MetadataLimit)?;
            if *bytes > MAX_TEXT_BYTES {
                return Err(HtmlError::MetadataLimit);
            }
        }
        for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
            if let ClipSource::Group(group) = &clip.source {
                visit(&group.timeline, depth + 1, count, bytes)?;
            }
        }
        Ok(())
    }
    visit(timeline, 0, &mut 0, &mut 0)
}

pub(super) fn append(
    html: &mut String,
    project: &Project,
    job: &HtmlJob,
    translator: &Translator,
) -> Result<()> {
    if job.video.captions != CaptionExport::Soft {
        return Ok(());
    }
    admit(&project.timeline)?;
    let cues = ct_engine::captions::plain_cues(project, job.video.range);
    if cues.is_empty() {
        return Ok(());
    }
    document::append(html, "<template id=\"caption-cues\">")?;
    for cue in cues {
        // Exact model subtraction happens in the collector before this final
        // conversion. Distinct ticks can still collapse at very large offsets.
        let start = cue.start.as_seconds();
        let end = cue.end.as_seconds();
        if !start.is_finite() || !end.is_finite() || start < 0.0 || end <= start {
            return Err(HtmlError::CaptionTime);
        }
        document::append(
            html,
            &format!("<span data-caption-start=\"{start}\" data-caption-end=\"{end}\">"),
        )?;
        document::escape(html, &cue.text)?;
        document::append(html, "</span>")?;
    }
    document::append(
        html,
        "</template><button id=\"captions-toggle\" type=\"button\" aria-pressed=\"true\">",
    )?;
    document::escape(html, &translator.format("html-player-captions", None))?;
    document::append(
        html,
        "</button><p id=\"captions-unsupported\" hidden role=\"status\">",
    )?;
    document::escape(
        html,
        &translator.format("html-player-captions-unsupported", None),
    )?;
    document::append(html, "</p>")
}
