//! SRT/WebVTT parsing without discarding cue extensions or document metadata.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid subtitle cue at line {line}: {reason}")]
pub struct CaptionError {
    pub line: usize,
    pub reason: &'static str,
}

fn timestamp(value: &str) -> Option<Time> {
    let value = value.replace(',', ".");
    let (seconds, millis) = value.rsplit_once('.')?;
    if millis.len() != 3 || !millis.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let parts: Vec<&str> = seconds.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut numbers = Vec::new();
    for part in &parts {
        if part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        numbers.push(part.parse::<i64>().ok()?);
    }
    let (h, m, s) = if numbers.len() == 3 {
        (numbers[0], numbers[1], numbers[2])
    } else {
        (0, numbers[0], numbers[1])
    };
    if m >= 60 || s >= 60 {
        return None;
    }
    let milliseconds = h
        .checked_mul(3_600_000)?
        .checked_add(m * 60_000 + s * 1_000 + millis.parse::<i64>().ok()?)?;
    milliseconds
        .checked_mul(crate::time::TICKS_PER_SECOND / 1000)
        .map(Time)
}

/// Nearest whole millisecond, the resolution of both subtitle formats.
fn millis(time: Time) -> i64 {
    ((time.ticks().max(0) as i128 * 1000 + i128::from(crate::time::TICKS_PER_SECOND) / 2)
        / i128::from(crate::time::TICKS_PER_SECOND)) as i64
}

fn stamp(ms: i64, format: CaptionFormat) -> String {
    let separator = if format == CaptionFormat::Srt {
        ','
    } else {
        '.'
    };
    format!(
        "{:02}:{:02}:{:02}{separator}{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

fn blocks(text: &str) -> Vec<(usize, Vec<&str>)> {
    let mut result = Vec::new();
    let mut current = Vec::new();
    let mut start = 1;
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                result.push((start, std::mem::take(&mut current)));
            }
            start = index + 2;
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        result.push((start, current));
    }
    result
}

fn parse_cues(text: &str, format: CaptionFormat) -> Result<Vec<Caption>, CaptionError> {
    let normalized = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut cues = Vec::new();
    for (line, block) in blocks(&normalized) {
        let first = block[0];
        if format == CaptionFormat::WebVtt
            && (first.starts_with("WEBVTT")
                || first == "STYLE"
                || first == "REGION"
                || first == "NOTE"
                || first.starts_with("NOTE ")
                || first.starts_with("NOTE\t"))
        {
            continue;
        }
        let Some(timing) = block.iter().position(|line| line.contains("-->")) else {
            return Err(CaptionError {
                line,
                reason: "missing timing line",
            });
        };
        if timing > 1 {
            return Err(CaptionError {
                line,
                reason: "more than one cue identifier",
            });
        }
        let (from, rest) = block[timing].split_once("-->").expect("found above");
        let rest = rest.trim();
        let split = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let start = timestamp(from.trim()).ok_or(CaptionError {
            line: line + timing,
            reason: "invalid start timestamp",
        })?;
        let end = timestamp(&rest[..split]).ok_or(CaptionError {
            line: line + timing,
            reason: "invalid end timestamp",
        })?;
        if end <= start {
            return Err(CaptionError {
                line: line + timing,
                reason: "end must follow start",
            });
        }
        cues.push(Caption {
            id: CaptionId(cues.len() as u64 + 1),
            start,
            end,
            text: block[timing + 1..].join("\n"),
            style: CaptionStyle::default(),
            fade: None,
            typewriter: None,
            slide_in: None,
            motion: None,
            identifier: (timing == 1).then(|| first.to_owned()),
            settings: rest[split..].trim().to_owned(),
        });
    }
    Ok(cues)
}

impl CaptionTrack {
    pub fn parse(text: &str, format: CaptionFormat) -> Result<Self, CaptionError> {
        let cues = parse_cues(text, format)?;
        Ok(Self {
            cues,
            camera_follow: false,
            original: (!text.is_empty()).then(|| Original {
                format,
                text: text.into(),
            }),
        })
    }

    pub fn export(&self, format: CaptionFormat) -> String {
        if let Some(original) = &self.original
            && original.format == format
            && let Ok(cues) = parse_cues(&original.text, format)
            && cues.len() == self.cues.len()
            && cues.iter().zip(&self.cues).all(|(a, b)| {
                a.start == b.start
                    && a.end == b.end
                    && a.text == b.text
                    && a.identifier == b.identifier
                    && a.settings == b.settings
            })
        {
            return original.text.clone();
        }
        let mut output = String::new();
        if format == CaptionFormat::WebVtt {
            output.push_str("WEBVTT\n\n");
            if let Some(original) = &self.original
                && original.format == format
            {
                let normalized = original
                    .text
                    .trim_start_matches('\u{feff}')
                    .replace("\r\n", "\n")
                    .replace('\r', "\n");
                for (_, block) in blocks(&normalized) {
                    if block[0].starts_with("WEBVTT") {
                        output = format!("{}\n\n", block.join("\n"));
                    } else if !block.iter().any(|line| line.contains("-->")) {
                        output.push_str(&block.join("\n"));
                        output.push_str("\n\n");
                    }
                }
            }
        }
        // Split, cut and copied cues keep their source identifier. SRT needs a
        // strictly sequential number and WebVTT identifiers must be unique.
        let mut identifiers = std::collections::HashSet::new();
        for (index, cue) in self.cues.iter().enumerate() {
            if format == CaptionFormat::Srt {
                output.push_str(&(index + 1).to_string());
                output.push('\n');
            } else if let Some(identifier) = &cue.identifier
                && identifiers.insert(identifier.as_str())
            {
                output.push_str(identifier);
                output.push('\n');
            }
            // Edits can leave sub-millisecond cues. Rounding both ends to the same
            // millisecond would write a zero-length cue that readers reject.
            let start = millis(cue.start);
            let end = millis(cue.end).max(start + 1);
            output.push_str(&format!(
                "{} --> {}",
                stamp(start, format),
                stamp(end, format)
            ));
            if !cue.settings.is_empty() {
                output.push(' ');
                output.push_str(&cue.settings);
            }
            output.push('\n');
            push_cue_text(&mut output, &cue.text, format);
            output.push_str("\n\n");
        }
        output
    }
}

/// A blank line ends a cue in both formats, so whitespace-only text lines are left
/// out of the file; WebVTT text must also not contain the timing arrow. The stored
/// cue text stays unchanged.
fn push_cue_text(output: &mut String, text: &str, format: CaptionFormat) {
    let mut first = true;
    for line in text
        .split(['\n', '\r'])
        .filter(|line| !line.trim().is_empty())
    {
        if !first {
            output.push('\n');
        }
        first = false;
        if format == CaptionFormat::WebVtt {
            output.push_str(&line.replace("-->", "--&gt;"));
        } else {
            output.push_str(line);
        }
    }
}

#[cfg(test)]
mod tests;
