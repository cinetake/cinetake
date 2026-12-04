use super::*;
use fields::Budget;
use std::collections::HashSet;

pub(super) fn metadata(m: &RecordingMetadata) -> io::Result<()> {
    if m.width == 0
        || m.height == 0
        || m.width > 8192
        || m.height > 8192
        || u64::from(m.width) * u64::from(m.height) > 40_000_000
        || m.duration == 0
        || m.duration > MAX_DURATION
        || m.audio_streams.len() > 7
    {
        return Err(invalid("output dimensions, duration or stream count"));
    }
    let r = m.frame_rate;
    if r.num == 0
        || r.den == 0
        || r.num > 1_000_000
        || r.den > 1_000_000
        || u64::from(r.num) > 120 * u64::from(r.den)
    {
        return Err(invalid("output frame rate"));
    }
    let (mut a, mut b) = (r.num, r.den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    if a != 1 {
        return Err(invalid("unreduced output frame rate"));
    }
    for s in &m.audio_streams {
        if !(8000..=192000).contains(&s.sample_rate)
            || !matches!(s.channels, 1 | 2)
            || s.language.as_deref().is_some_and(|l| !fields::language(l))
        {
            return Err(invalid("output audio stream"));
        }
    }
    Ok(())
}

pub(super) fn recording(s: &RecordingSpec) -> io::Result<()> {
    metadata(&s.media)?;
    let mut budget = Budget::default();
    budget.values(128)?;
    if !fields::id(&s.package_id)
        || !fields::datetime(&s.created_at)
        || s.language.as_deref().is_some_and(|l| !fields::language(l))
        || s.range_duration == 0
        || s.range_duration > s.media.duration
        || s.chapters.len() > 100_000
    {
        return Err(invalid("recording identity, clock or language"));
    }
    budget.text(&s.generator_name, 128)?;
    budget.text(&s.generator_version, 64)?;
    if let Some(title) = &s.title {
        budget.text(title, 512)?;
    }
    let mut previous = None;
    let mut ids = HashSet::new();
    for c in &s.chapters {
        budget.values(6)?;
        if !fields::id(&c.id)
            || !ids.insert(c.id.as_str())
            || c.start >= s.range_duration
            || c.start >= s.media.duration
            || previous.is_some_and(|p| c.start <= p)
        {
            return Err(invalid("recording chapters"));
        }
        budget.text(&c.id, 128)?;
        budget.text(&c.title, 512)?;
        previous = Some(c.start);
    }
    rights(&s.rights, &mut budget)?;
    provenance(&s.provenance, &s.media, &mut budget)?;
    let d = &s.disclosure;
    if let Some(reviewer) = &d.reviewed_by {
        budget.text(&reviewer.name, 512)?;
        if !fields::datetime(&reviewer.reviewed_at) {
            return Err(invalid("review date"));
        }
    } else if d.deepfake != ReviewState::Unreviewed || d.youtube_gen_ai != ReviewState::Unreviewed {
        return Err(invalid("reviewed disclosure needs reviewer"));
    }
    Ok(())
}

/// The user's own declarations alone, by the same rules `recording` applies to
/// them. A form can be checked before any render or package exists; segments
/// need media and are never part of a form.
pub(super) fn declarations(r: &Rights, p: &Provenance, language: Option<&str>) -> io::Result<()> {
    if language.is_some_and(|l| !fields::language(l)) {
        return Err(invalid("recording identity, clock or language"));
    }
    if p.segments.is_some() || p.segments_complete.is_some() {
        return Err(invalid("provenance segments"));
    }
    let mut budget = Budget::default();
    rights(r, &mut budget)?;
    declaration(p, &mut budget)
}

fn rights(r: &Rights, budget: &mut Budget) -> io::Result<()> {
    budget.text(&r.license, 512)?;
    budget.text(&r.source, 2048)?;
    if let Some(a) = &r.attribution {
        budget.text(a, 2048)?;
    }
    Ok(())
}

fn reasons(values: &[String], budget: &mut Budget) -> io::Result<()> {
    if values.len() > 32 {
        return Err(invalid("provenance reasons"));
    }
    let mut unique = HashSet::new();
    for v in values {
        if v.is_empty()
            || v.len() > 32
            || !v.as_bytes()[0].is_ascii_lowercase()
            || !v
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            || !unique.insert(v.as_str())
        {
            return Err(invalid("provenance reason"));
        }
        budget.text(v, 32)?;
    }
    Ok(())
}

fn provenance(p: &Provenance, media: &RecordingMetadata, budget: &mut Budget) -> io::Result<()> {
    declaration(p, budget)?;
    segments(p, media, budget)
}

fn declaration(p: &Provenance, budget: &mut Budget) -> io::Result<()> {
    reasons(&p.reasons, budget)?;
    if let Some(a) = &p.asserted_by {
        budget.text(&a.name, 512)?;
    }
    match p.status {
        ProvenanceStatus::Unknown => {
            if !p.reasons.is_empty() || p.segments.is_some() || p.segments_complete.is_some() {
                return Err(invalid("unknown provenance"));
            }
        }
        ProvenanceStatus::DeclaredNonSynthetic => {
            if !p.reasons.is_empty()
                || p.segments.is_some()
                || p.segments_complete.is_some()
                || !p
                    .asserted_by
                    .as_ref()
                    .is_some_and(|a| a.kind == AssertionKind::User)
            {
                return Err(invalid(
                    "non-synthetic provenance requires user declaration",
                ));
            }
        }
        ProvenanceStatus::Synthetic => {
            if p.reasons.is_empty() || p.asserted_by.is_none() {
                return Err(invalid("synthetic provenance declaration"));
            }
        }
    }
    if p.segments_complete.is_some() && p.segments.is_none() {
        return Err(invalid("complete provenance requires segments"));
    }
    Ok(())
}

fn segments(p: &Provenance, media: &RecordingMetadata, budget: &mut Budget) -> io::Result<()> {
    if let Some(segments) = &p.segments {
        if segments.is_empty() || segments.len() > 100_000 {
            return Err(invalid("provenance segments"));
        }
        let mut ends = [0u64; 8];
        for segment in segments {
            budget.values(10)?;
            let stream = match segment.stream {
                SegmentStream::Video(VideoStream::Video) => 7,
                SegmentStream::Audio(i) if usize::from(i) < media.audio_streams.len() => {
                    usize::from(i)
                }
                _ => return Err(invalid("provenance audio ordinal")),
            };
            let end = u128::from(segment.start) + u128::from(segment.duration);
            if segment.duration == 0
                || end > u128::from(media.duration)
                || segment.start < ends[stream]
                || segment.reasons.is_empty()
                || segment.reasons.iter().any(|r| !p.reasons.contains(r))
            {
                return Err(invalid("provenance segment interval"));
            }
            reasons(&segment.reasons, budget)?;
            ends[stream] = end as u64;
        }
    }
    Ok(())
}
