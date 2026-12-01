//! Captured-language HTML and bounded canonical chapter metadata.
use super::*;
use ct_i18n::Translator;
use ct_model::{ClipSource, Timeline};
use std::fmt::Write as _;

pub(super) struct Documents {
    pub html: String,
    pub training: bool,
    pub scorm: Option<scorm::Document>,
}

/// Bounds raw metadata before the shared resolver clones labels/addresses. The
/// admission deliberately includes hidden and trimmed metadata, without a second
/// approximate source-clock resolver. It is not an RSS or rendering-time bound.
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
        let mut charge = |label: &str| -> Result<()> {
            *count = count.checked_add(1).ok_or(HtmlError::MetadataLimit)?;
            *bytes = bytes
                .checked_add(label.len())
                .ok_or(HtmlError::MetadataLimit)?;
            if *count > MAX_MARKERS || *bytes > MAX_MARKER_BYTES {
                return Err(HtmlError::MetadataLimit);
            }
            Ok(())
        };
        for marker in &timeline.markers {
            charge(&marker.label)?;
        }
        for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
            for marker in &clip.markers {
                charge(&marker.label)?;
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

pub(super) fn append(out: &mut String, text: &str) -> Result<()> {
    if text.len() > MAX_DOCUMENT_BYTES.saturating_sub(out.len()) {
        return Err(HtmlError::MetadataLimit);
    }
    out.push_str(text);
    Ok(())
}

pub(super) fn escape(out: &mut String, text: &str) -> Result<()> {
    for ch in text.chars() {
        match ch {
            '&' => append(out, "&amp;")?,
            '<' => append(out, "&lt;")?,
            '>' => append(out, "&gt;")?,
            '"' => append(out, "&quot;")?,
            '\'' => append(out, "&#39;")?,
            _ => {
                let mut encoded = [0; 4];
                append(out, ch.encode_utf8(&mut encoded))?;
            }
        }
    }
    Ok(())
}

pub(super) fn build(project: &Project, job: &HtmlJob) -> Result<Documents> {
    let mut training = training::collect(project, job.video.range)?;
    let is_scorm = job.profile == PackageProfile::Scorm12;
    training.enabled |= is_scorm;
    let translator = Translator::new(job.language);
    let label = |key| translator.format(key, None);
    let chapters = if job.video.chapters {
        admit(&project.timeline)?;
        ct_engine::export::collect_chapters(project, job.video.range, |index| {
            let args = [("number", ct_i18n::Value::from(index as i64))]
                .into_iter()
                .collect();
            translator.format("html-player-chapter", Some(&args))
        })
    } else {
        Vec::new()
    };
    let mut html = String::new();
    append(&mut html, "<!doctype html><html lang=\"")?;
    escape(&mut html, job.language.code())?;
    append(
        &mut html,
        "\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>",
    )?;
    escape(&mut html, &job.title)?;
    append(
        &mut html,
        "</title><link rel=\"stylesheet\" href=\"player.css\"><script src=\"player.js\" defer></script>",
    )?;
    if training.enabled {
        append(
            &mut html,
            "<link rel=\"stylesheet\" href=\"training.css\"><script src=\"training.js\" defer></script>",
        )?;
    }
    if is_scorm {
        append(
            &mut html,
            "<script src=\"scorm12.js\" defer></script><script src=\"scorm-bootstrap.js\" defer></script>",
        )?;
    }
    append(&mut html, "</head><body><main><h1>")?;
    escape(&mut html, &job.title)?;
    append(&mut html, "</h1>")?;
    if training.enabled {
        append(&mut html, "<div id=\"training-video\">")?;
    }
    append(
        &mut html,
        "<video id=\"video\" controls preload=\"metadata\" src=\"video.mp4\" aria-label=\"",
    )?;
    escape(&mut html, &label("html-player-video"))?;
    if training.enabled {
        append(&mut html, "\" controlsList=\"nofullscreen")?;
    }
    append(&mut html, "\">")?;
    escape(&mut html, &label("html-player-unsupported"))?;
    append(&mut html, "</video>")?;
    if training.enabled {
        training::overlay(&mut html, &training)?;
        append(&mut html, "</div>")?;
    }
    captions::append(&mut html, project, job, &translator)?;
    if !chapters.is_empty() {
        append(
            &mut html,
            "<nav aria-labelledby=\"contents\"><h2 id=\"contents\">",
        )?;
        escape(&mut html, &label("html-player-contents"))?;
        append(&mut html, "</h2><ol>")?;
        for chapter in chapters {
            let start = chapter.start.as_seconds();
            let end = chapter.end.as_seconds();
            if !start.is_finite() || !end.is_finite() || start < 0.0 || end <= start {
                return Err(HtmlError::MetadataLimit);
            }
            // Rust's numeric Display is locale-independent and round-trippable.
            let mut attributes = String::new();
            write!(
                &mut attributes,
                "<li><button type=\"button\" data-start=\"{start}\" data-end=\"{end}\">"
            )
            .unwrap();
            append(&mut html, &attributes)?;
            escape(&mut html, &chapter.title)?;
            append(&mut html, "</button></li>")?;
        }
        append(&mut html, "</ol></nav>")?;
    }
    training::append(&mut html, &training, &translator, is_scorm)?;
    let scorm = if is_scorm {
        Some(scorm::append(&mut html, job, &translator)?)
    } else {
        None
    };
    append(&mut html, "<p class=\"usage\">")?;
    escape(&mut html, &label("html-player-usage"))?;
    append(&mut html, "</p></main></body></html>\n")?;
    Ok(Documents {
        html,
        training: training.enabled,
        scorm,
    })
}
