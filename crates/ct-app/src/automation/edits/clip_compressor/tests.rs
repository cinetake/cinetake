//! Generated metadata only; Root owns actual MCP/PCM/Undo acceptance.
use super::*;
use ct_model::{
    ClipSource, MediaId, Time,
    audio::{Limiter, NoiseRemoval, Normalize},
};

fn parameters() -> Parameters {
    Parameters {
        threshold_millidb: -20_000,
        ratio_milli: 4000,
        attack_micros: 10_000,
        release_ms: 120,
        makeup_millidb: 6000,
        knee_millidb: 6000,
    }
}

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
    clip.audio.effects.normalize = Some(Normalize { peak_db: -2.0 });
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
fn unit_conversion_boundaries_noop_and_invalid_clear_change_only_the_exact_compressor_slot() {
    let (original, id) = fixture();
    for value in [
        parameters(),
        Parameters {
            threshold_millidb: -60_000,
            ratio_milli: 1000,
            attack_micros: 100,
            release_ms: 10,
            makeup_millidb: 0,
            knee_millidb: 0,
        },
        Parameters {
            threshold_millidb: 0,
            ratio_milli: 20_000,
            attack_micros: 200_000,
            release_ms: 2000,
            makeup_millidb: 24_000,
            knee_millidb: 24_000,
        },
    ] {
        let mut timeline = original.clone();
        let mut expected = original.clone();
        let at = expected.find(id).unwrap();
        expected.tracks[at.track].clips[at.index]
            .audio
            .effects
            .compressor = Some(Compressor {
            threshold_db: value.threshold_millidb as f32 / 1000.0,
            ratio: value.ratio_milli as f32 / 1000.0,
            attack_ms: value.attack_micros as f32 / 1000.0,
            release_ms: value.release_ms as f32,
            makeup_db: value.makeup_millidb as f32 / 1000.0,
            knee_db: value.knee_millidb as f32 / 1000.0,
        });
        set(&mut timeline, id, value).unwrap();
        assert_eq!(
            timeline, expected,
            "limiter, envelope, fades, partner and all other saved data remain exact"
        );
        let same = timeline.clone();
        set(&mut timeline, id, value).unwrap();
        assert_eq!(timeline, same, "equal compressor is an admitted no-op");
        clear(&mut timeline, id).unwrap();
        assert_eq!(timeline, original);
        clear(&mut timeline, id).unwrap();
        assert_eq!(timeline, original, "absent removal is a no-op");
    }
    let mut timeline = original.clone();
    let at = timeline.find(id).unwrap();
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .compressor = Some(Compressor {
        threshold_db: -0.0,
        ratio: 1.0,
        attack_ms: 0.1,
        release_ms: 10.0,
        makeup_db: -0.0,
        knee_db: -0.0,
    });
    let bytes = serde_json::to_vec(&timeline).unwrap();
    set(
        &mut timeline,
        id,
        Parameters {
            threshold_millidb: 0,
            ratio_milli: 1000,
            attack_micros: 100,
            release_ms: 10,
            makeup_millidb: 0,
            knee_millidb: 0,
        },
    )
    .unwrap();
    assert_eq!(
        serde_json::to_vec(&timeline).unwrap(),
        bytes,
        "equal negative-zero bits are preserved"
    );
    timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .compressor = Some(Compressor {
        threshold_db: f32::NAN,
        ratio: f32::INFINITY,
        ..Compressor::default()
    });
    clear(&mut timeline, id).unwrap();
    assert_eq!(
        timeline, original,
        "invalid old compressor can be removed without unrelated repair"
    );
}

#[test]
fn every_independent_bound_and_original_identity_audio_lock_guard_refuses_unchanged() {
    let (original, id) = fixture();
    let good = parameters();
    for value in [
        Parameters {
            threshold_millidb: -60_001,
            ..good
        },
        Parameters {
            threshold_millidb: 1,
            ..good
        },
        Parameters {
            ratio_milli: 999,
            ..good
        },
        Parameters {
            ratio_milli: 20_001,
            ..good
        },
        Parameters {
            attack_micros: 99,
            ..good
        },
        Parameters {
            attack_micros: 200_001,
            ..good
        },
        Parameters {
            release_ms: 9,
            ..good
        },
        Parameters {
            release_ms: 2001,
            ..good
        },
        Parameters {
            makeup_millidb: 24_001,
            ..good
        },
        Parameters {
            knee_millidb: u64::MAX,
            ..good
        },
    ] {
        let mut timeline = original.clone();
        assert!(set(&mut timeline, id, value).is_err());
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
        assert!(set(&mut timeline, target, good).is_err());
        assert_eq!(timeline, before);
        assert!(
            clear(&mut timeline, target).is_err(),
            "clear admission reason {reason}"
        );
        assert_eq!(timeline, before);
    }
}
