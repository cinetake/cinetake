//! Generated metadata only; Root owns ordinary mixer/MCP/Undo acceptance.
use super::*;
use ct_model::{
    ClipSource, MediaId, Time,
    audio::{Compressor, Leveling, NoiseRemoval, Normalize},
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
    clip.audio.effects.leveling = Some(Leveling { target_lufs: -16.0 });
    clip.audio.effects.normalize = Some(Normalize { peak_db: -2.0 });
    clip.audio.effects.compressor = Some(Compressor::default());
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
fn set_clear_and_equal_values_preserve_every_other_saved_audio_field_and_linked_partner() {
    let (original, id) = fixture();
    for (ceiling, release) in [(-24_000, 1), (-1250, 80), (0, 1000)] {
        let mut timeline = original.clone();
        let mut expected = original.clone();
        let at = expected.find(id).unwrap();
        expected.tracks[at.track].clips[at.index]
            .audio
            .effects
            .limiter = Some(Limiter {
            ceiling_db: ceiling as f32 / 1000.0,
            release_ms: release as f32,
        });
        set(&mut timeline, id, ceiling, release).unwrap();
        assert_eq!(
            timeline, expected,
            "only the one exact limiter slot is replaced"
        );
        let equal = timeline.clone();
        set(&mut timeline, id, ceiling, release).unwrap();
        assert_eq!(timeline, equal, "equality is an admitted no-op");
        clear(&mut timeline, id).unwrap();
        assert_eq!(timeline, original);
        clear(&mut timeline, id).unwrap();
        assert_eq!(timeline, original, "an absent limiter stays a no-op");
    }
    let mut timeline = original.clone();
    let at = timeline.find(id).unwrap();
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .limiter = Some(Limiter {
        ceiling_db: -0.0,
        release_ms: 80.0,
    });
    let bits = serde_json::to_vec(&timeline).unwrap();
    set(&mut timeline, id, 0, 80).unwrap();
    assert_eq!(
        serde_json::to_vec(&timeline).unwrap(),
        bits,
        "equal -0 is not normalized"
    );
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .limiter = Some(Limiter {
        ceiling_db: f32::NAN,
        release_ms: f32::INFINITY,
    });
    clear(&mut timeline, id).unwrap();
    assert_eq!(
        timeline, original,
        "invalid legacy slot can be removed without normalizing other effects"
    );
}

#[test]
fn independent_bounds_unique_target_audio_source_and_original_lock_guards_refuse_unchanged() {
    let (original, id) = fixture();
    for (ceiling, release) in [
        (-24_001, 80),
        (1, 80),
        (i64::MIN, 80),
        (i64::MAX, 80),
        (-1000, 0),
        (-1000, 1001),
        (-1000, u64::MAX),
    ] {
        let mut timeline = original.clone();
        assert!(set(&mut timeline, id, ceiling, release).is_err());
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
        assert!(set(&mut timeline, target, -1000, 80).is_err());
        assert_eq!(timeline, before);
        assert!(
            clear(&mut timeline, target).is_err(),
            "clear admission reason {reason}"
        );
        assert_eq!(timeline, before);
    }
}
