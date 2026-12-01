//! Conservative opt-in numeric/feature domain, never normal mixer admission.
use super::*;

fn bounded(value: f32, lo: f32, hi: f32) -> bool {
    value.is_finite() && (lo..=hi).contains(&value)
}

fn unsupported(detail: &'static str) -> CheckedMixError {
    CheckedMixError::Unsupported(detail)
}

fn clip_settings(clip: &Clip) -> Result<(), CheckedMixError> {
    let audio = &clip.audio;
    if clip.source_in < Time::ZERO
        || !bounded(audio.pitch, -12.0, 12.0)
        || audio.fade_in < Time::ZERO
        || audio.fade_out < Time::ZERO
        || !bounded(audio.volume.value, 0.0, MAX_SAMPLE)
        || audio
            .volume
            .keyframes
            .iter()
            .any(|key| !bounded(key.value, 0.0, MAX_SAMPLE))
        || audio.volume.keyframes.windows(2).any(|keys| {
            let span = i128::from(keys[1].time.ticks()) - i128::from(keys[0].time.ticks());
            span <= 0 || span > i128::from(i64::MAX)
        })
        || audio.volume.keyframes.iter().any(|key| {
            i128::from(clip.duration.ticks()) - i128::from(key.time.ticks().min(0))
                > i128::from(i64::MAX)
        })
    {
        return Err(unsupported(
            "clip gain, pitch, fade or envelope exceeds the checked numeric domain",
        ));
    }
    let effects = &audio.effects;
    if effects
        .leveling
        .is_some_and(|l| !bounded(l.target_lufs, -200.0, 0.0))
        || effects
            .normalize
            .is_some_and(|n| !bounded(n.peak_db, -200.0, 0.0))
        || effects
            .noise_removal
            .is_some_and(|n| !bounded(n.amount, 0.0, 1.0))
        || effects.compressor.is_some_and(|c| {
            !bounded(c.threshold_db, -200.0, 0.0)
                || !bounded(c.ratio, 1.0, 100.0)
                || !bounded(c.attack_ms, 0.0, 60_000.0)
                || !bounded(c.release_ms, 0.0, 60_000.0)
                || !bounded(c.makeup_db, -120.0, 24.0)
                || !bounded(c.knee_db, 0.0, 60.0)
        })
        || effects.limiter.is_some_and(|l| {
            !bounded(l.ceiling_db, -120.0, 0.0) || !bounded(l.release_ms, 0.0, 60_000.0)
        })
        || effects.equalizer.is_some_and(|eq| {
            use ct_model::audio::Equalizer;
            let gain = Equalizer::MAX_GAIN_DB;
            let range = |r: std::ops::RangeInclusive<f32>| (*r.start(), *r.end());
            let (hp_lo, hp_hi) = range(Equalizer::HIGH_PASS_HZ);
            let (mid_lo, mid_hi) = range(Equalizer::MID_HZ);
            !bounded(eq.high_pass_hz, hp_lo, hp_hi)
                || !bounded(eq.mid_hz, mid_lo, mid_hi)
                || [eq.low_db, eq.mid_db, eq.high_db]
                    .into_iter()
                    .any(|db| !bounded(db, -gain, gain))
        })
    {
        return Err(unsupported(
            "DSP settings exceed the checked finite numeric domain",
        ));
    }
    Ok(())
}

pub(super) fn validate(
    project: &Project,
    timeline: &ct_model::Timeline,
) -> Result<(), CheckedMixError> {
    for track in timeline.tracks.iter().filter(|track| !track.muted) {
        for clip in track.clips.iter().filter(|clip| !clip.is_still()) {
            let routed = match &clip.source {
                ClipSource::Group(group) => {
                    validate(project, &group.timeline)?;
                    // Match the normal mixer's route decision even if every inner
                    // track is muted; no unchecked wrapper analysis may be reached.
                    clip.source.has_audio()
                }
                ClipSource::Media {
                    media,
                    audio_stream: Some(stream),
                    ..
                } => {
                    let mut items = project.media.iter().filter(|item| item.id == *media);
                    let item = items.next().ok_or(CheckedMixError::MissingMedia(*media))?;
                    if items.next().is_some() {
                        return Err(CheckedMixError::InvalidProject(
                            "ambiguous media identity".into(),
                        ));
                    }
                    if item
                        .info
                        .audio
                        .iter()
                        .filter(|audio| audio.index == *stream)
                        .count()
                        != 1
                    {
                        return Err(CheckedMixError::MissingStream {
                            media: *media,
                            stream: *stream,
                        });
                    }
                    true
                }
                // An explicitly detached/missing audio stream is intentional silence.
                _ => false,
            };
            if routed || crate::click_audio::has_click_audio(clip) {
                clip_settings(clip)?;
            }
        }
        if !bounded(track.volume, 0.0, MAX_SAMPLE)
            || track.ducking.is_some_and(|d| {
                !bounded(d.depth_db, 0.0, 120.0)
                    || !bounded(d.threshold_db, -200.0, 0.0)
                    || !bounded(d.attack_ms, 0.0, 60_000.0)
                    || !bounded(d.release_ms, 0.0, 60_000.0)
            })
        {
            return Err(unsupported(
                "track gain/ducking exceeds the checked finite numeric domain",
            ));
        }
    }
    Ok(())
}
