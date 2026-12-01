//! Saved metadata only; Root owns actual MCP/normal measurement/mixer acceptance.
use super::*;
use ct_model::{
    ClipSource, MediaId, Time,
    audio::{Compressor, Limiter, NoiseRemoval},
};

fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(7),
            video_stream: None,
            audio_stream: Some(3),
        },
        Time::from_millis(100),
        Some(Time::from_millis(4000)),
    );
    clip.name = Some("Saved audio metadata".into());
    clip.audio.volume.set_at(Time::from_millis(500), 0.25, true);
    clip.audio.fade_in = Time::from_millis(120);
    clip.audio.fade_out = Time::from_millis(180);
    clip.audio.pitch = 3.0;
    clip.audio.keep_pitch = false;
    clip.audio.effects.noise_removal = Some(NoiseRemoval { amount: 0.25 });
    clip.audio.effects.compressor = Some(Compressor::default());
    clip.audio.effects.limiter = Some(Limiter::default());
    let first = timeline.insert_clip(0, clip.clone()).unwrap();
    let second = timeline.insert_clip(1, clip).unwrap();
    timeline.link_clips(&[first, second]).unwrap();
    timeline.captions.add(
        Time::ZERO,
        Time::from_millis(1000),
        "Saved manual caption".into(),
    );
    timeline.add_marker(Time::from_millis(500), "Saved marker");
    (timeline, first)
}

#[test]
fn mutually_exclusive_setters_and_named_clear_preserve_other_effects_envelopes_and_partners() {
    let (original, id) = fixture();
    let at = original.find(id).unwrap();
    for (level, peak) in [(-36_000, -24_000), (-16_000, -1250), (-6000, 0)] {
        let mut timeline = original.clone();
        let mut leveled = original.clone();
        leveled.tracks[at.track].clips[at.index]
            .audio
            .effects
            .leveling = Some(Leveling {
            target_lufs: level as f32 / 1000.0,
        });
        set_leveling(&mut timeline, id, level).unwrap();
        assert_eq!(timeline, leveled);
        set_leveling(&mut timeline, id, level).unwrap();
        clear_normalize(&mut timeline, id).unwrap();
        assert_eq!(
            timeline, leveled,
            "equal target and absent named clear are noops"
        );
        let mut normalized = original.clone();
        normalized.tracks[at.track].clips[at.index]
            .audio
            .effects
            .normalize = Some(Normalize {
            peak_db: peak as f32 / 1000.0,
        });
        set_normalize(&mut timeline, id, peak).unwrap();
        assert_eq!(
            timeline, normalized,
            "Normalize also removes existing Leveling"
        );
        set_normalize(&mut timeline, id, peak).unwrap();
        clear_leveling(&mut timeline, id).unwrap();
        assert_eq!(timeline, normalized);
        // BothSome is a possible raw old config; equality of the chosen target
        // must not retain the opposite slot or hide the required actual edit.
        timeline.tracks[at.track].clips[at.index]
            .audio
            .effects
            .leveling = Some(Leveling {
            target_lufs: level as f32 / 1000.0,
        });
        set_normalize(&mut timeline, id, peak).unwrap();
        assert_eq!(timeline, normalized, "same Normalize still clears Leveling");
        timeline.tracks[at.track].clips[at.index]
            .audio
            .effects
            .leveling = Some(Leveling {
            target_lufs: level as f32 / 1000.0,
        });
        set_leveling(&mut timeline, id, level).unwrap();
        assert_eq!(timeline, leveled, "same Leveling still clears Normalize");
        clear_leveling(&mut timeline, id).unwrap();
        assert_eq!(
            timeline, original,
            "unrelated effects, links and all saved fields remain exact"
        );
    }
    let mut timeline = original.clone();
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .normalize = Some(Normalize { peak_db: -0.0 });
    let bits = serde_json::to_vec(&timeline).unwrap();
    set_normalize(&mut timeline, id, 0).unwrap();
    assert_eq!(
        serde_json::to_vec(&timeline).unwrap(),
        bits,
        "genuine equality keeps -0 bits"
    );
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .leveling = Some(Leveling {
        target_lufs: f32::NAN,
    });
    clear_leveling(&mut timeline, id).unwrap();
    assert_eq!(
        serde_json::to_vec(&timeline).unwrap(),
        bits,
        "clearing bad Leveling preserves Normalize"
    );
    clear_normalize(&mut timeline, id).unwrap();
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .leveling = Some(Leveling { target_lufs: -16.0 });
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .normalize = Some(Normalize {
        peak_db: f32::INFINITY,
    });
    clear_normalize(&mut timeline, id).unwrap();
    let mut expected = original.clone();
    expected.tracks[at.track].clips[at.index]
        .audio
        .effects
        .leveling = Some(Leveling { target_lufs: -16.0 });
    assert_eq!(
        timeline, expected,
        "clearing bad Normalize preserves Leveling"
    );
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .normalize = Some(Normalize { peak_db: f32::NAN });
    set_leveling(&mut timeline, id, -16_000).unwrap();
    assert_eq!(
        timeline, expected,
        "valid set removes an invalid opposite target"
    );
}

#[test]
fn independent_target_bounds_and_unique_original_lock_audio_guards_refuse_unchanged() {
    let (original, id) = fixture();
    for invalid in [-36_001, -5999, i64::MIN, i64::MAX] {
        let mut timeline = original.clone();
        assert!(set_leveling(&mut timeline, id, invalid).is_err());
        assert_eq!(timeline, original);
    }
    for invalid in [-24_001, 1, i64::MIN, i64::MAX] {
        let mut timeline = original.clone();
        assert!(set_normalize(&mut timeline, id, invalid).is_err());
        assert_eq!(timeline, original);
    }
    for reason in 0..4 {
        let mut timeline = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => timeline.tracks[1].clips[0].id = id,
            2 => timeline.tracks[0].locked = true,
            3 => timeline.tracks[0].clips[0].source = ClipSource::Color([1, 2, 3, 255]),
            _ => {}
        }
        let before = timeline.clone();
        assert!(set_leveling(&mut timeline, target, -16_000).is_err());
        assert!(set_normalize(&mut timeline, target, -1000).is_err());
        assert!(clear_leveling(&mut timeline, target).is_err());
        assert!(clear_normalize(&mut timeline, target).is_err());
        assert_eq!(
            timeline, before,
            "all four admission paths preserve reason {reason}"
        );
    }
}
