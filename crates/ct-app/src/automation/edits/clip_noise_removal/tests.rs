//! Generated saved metadata only; Root owns actual normal PCM/MCP/Undo checks.
use super::*;
use ct_model::{
    ClipSource, MediaId, Time,
    audio::{Compressor, Leveling, Limiter},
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
    clip.audio.effects.leveling = Some(Leveling::default());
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
fn explicit_zero_amount_noop_and_invalid_clear_preserve_other_effects_envelopes_and_partners() {
    let (original, id) = fixture();
    for (amount_ppm, literal) in [(0, 0.0), (250_000, 0.25), (1_000_000, 1.0)] {
        let mut timeline = original.clone();
        let mut expected = original.clone();
        let at = expected.find(id).unwrap();
        expected.tracks[at.track].clips[at.index]
            .audio
            .effects
            .noise_removal = Some(NoiseRemoval { amount: literal });
        set(&mut timeline, id, amount_ppm).unwrap();
        assert_eq!(
            timeline, expected,
            "only the exact noise-removal slot changes, including present Some0"
        );
        let same = timeline.clone();
        set(&mut timeline, id, amount_ppm).unwrap();
        assert_eq!(timeline, same, "equal amount is a true no-op");
        clear(&mut timeline, id).unwrap();
        assert_eq!(timeline, original);
        clear(&mut timeline, id).unwrap();
        assert_eq!(timeline, original, "absent clear stays a no-op");
    }
    let mut timeline = original.clone();
    let at = timeline.find(id).unwrap();
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .noise_removal = Some(NoiseRemoval { amount: -0.0 });
    let bytes = serde_json::to_vec(&timeline).unwrap();
    set(&mut timeline, id, 0).unwrap();
    assert_eq!(
        serde_json::to_vec(&timeline).unwrap(),
        bytes,
        "equal negative zero is not normalized"
    );
    for invalid in [f32::NAN, f32::INFINITY, -1.0, 2.0] {
        timeline.tracks[at.track].clips[at.index]
            .audio
            .effects
            .noise_removal = Some(NoiseRemoval { amount: invalid });
        clear(&mut timeline, id).unwrap();
        assert_eq!(
            timeline, original,
            "recovery clear does not validate an old invalid amount"
        );
    }
}

#[test]
fn independent_amount_bounds_unique_id_original_lock_and_audio_source_refuse_unchanged() {
    let (original, id) = fixture();
    for invalid in [1_000_001, u64::MAX] {
        let mut timeline = original.clone();
        assert!(set(&mut timeline, id, invalid).is_err());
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
        assert!(
            set(&mut timeline, target, 0).is_err(),
            "Some0 still needs admission"
        );
        assert_eq!(timeline, before);
        assert!(
            clear(&mut timeline, target).is_err(),
            "absent clear admission reason {reason}"
        );
        assert_eq!(timeline, before);
    }
}
