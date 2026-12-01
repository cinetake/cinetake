//! Reuse audio history across visual revisions without reusing old visual state.
use std::collections::BTreeMap;

use ct_model::annotation::{AnnotationKind, AudioVisualizerSource};
use ct_model::{Clip, ClipId, ClipSource, Project, Time, Timeline, Track};

use crate::audio_levels::PayloadMode;

/// Whether an accepted audio manifest can serve the candidate's declarations.
///
/// This conservative, metadata-only query never reads files or creates native
/// owners. Render the candidate's current visual state, not the retained snapshot.
/// Document/focus identity and explicit same-path media refresh are separate app
/// epochs and must still invalidate. Equal paths cannot prove unchanged bytes.
pub fn compatible(old: &Project, new: &Project) -> bool {
    let rate = old.settings.frame_rate;
    rate.num != 0
        && rate.den != 0
        && old.settings.sample_rate != 0
        && old.settings.frame_rate == new.settings.frame_rate
        && old.settings.sample_rate == new.settings.sample_rate
        && old.media == new.media
        // A compatible old owner must not hide new ambiguous/invalid routing.
        && super::collect::declared(old, super::MAX_SOURCES).is_ok()
        && super::collect::declared(new, super::MAX_SOURCES).is_ok()
        && timeline(&old.timeline, &new.timeline, rate.frame_duration())
}

fn timeline(old: &Timeline, new: &Timeline, frame: Time) -> bool {
    old.tracks.len() == new.tracks.len()
        && declarations(old) == declarations(new)
        && old.tracks.iter().zip(&new.tracks).all(|(a, b)| {
            a.id == b.id
                && a.muted == b.muted
                && a.volume == b.volume
                && a.ducking == b.ducking
                && track(a, b, frame)
        })
}

fn declarations(timeline: &Timeline) -> BTreeMap<ClipId, (AudioVisualizerSource, PayloadMode)> {
    timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter_map(|clip| {
            let ClipSource::Annotation(annotation) = &clip.source else {
                return None;
            };
            let mode = match annotation.kind {
                AnnotationKind::AudioLevelBars => PayloadMode::Peaks,
                AnnotationKind::AudioWaveform => PayloadMode::Waveform,
                AnnotationKind::AudioSpectrum => PayloadMode::Spectrum,
                _ => return None,
            };
            Some((clip.id, (annotation.audio_source, mode)))
        })
        .collect()
}

fn relevant(clip: &Clip) -> bool {
    matches!(
        clip.source,
        // Even a silent group can own local declarations and their source clock.
        ClipSource::Group(_)
            | ClipSource::Media {
                audio_stream: Some(_),
                ..
            }
    ) || crate::click_audio::has_click_audio(clip)
}

fn track(old: &Track, new: &Track, frame: Time) -> bool {
    let mut a = old
        .clips
        .iter()
        .enumerate()
        .filter(|(_, clip)| relevant(clip));
    let mut b = new
        .clips
        .iter()
        .enumerate()
        .filter(|(_, clip)| relevant(clip));
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (Some((ai, a)), Some((bi, b))) => {
                if !clip(a, b, frame)
                    || !crate::timed_voice::same_neighbors(&old.clips, ai, &new.clips, bi, frame)
                {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

fn clip(old: &Clip, new: &Clip, frame: Time) -> bool {
    old.id == new.id
        && old.start == new.start
        && old.duration == new.duration
        && old.source_in == new.source_in
        && old.source_len == new.source_len
        && old.speed == new.speed
        && old.audio == new.audio
        && old.cursor.click_sound == new.cursor.click_sound
        && match (&old.source, &new.source) {
            (ClipSource::Group(a), ClipSource::Group(b)) => {
                timeline(&a.timeline, &b.timeline, frame)
            }
            _ => old.source == new.source,
        }
}

#[cfg(test)]
mod tests;
