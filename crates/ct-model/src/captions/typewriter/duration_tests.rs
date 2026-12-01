use super::*;

#[test]
fn explicit_reveal_duration_is_exact_used_state_and_recognizes_the_legacy_preset() {
    let cue = Time::from_millis(2000);
    for reveal in [Time::ZERO, Time(1), Time::from_millis(400) + Time(7), cue] {
        let effect = CaptionTypewriter::with_reveal_duration(cue, reveal).unwrap();
        effect.validate().unwrap();
        assert_eq!(effect.reveal_duration(cue), Some(reveal));
        assert_eq!(
            effect.progress_at(Time::ZERO),
            if reveal == Time::ZERO { 1.0 } else { 0.0 }
        );
        assert_eq!(effect.progress_at(reveal), 1.0);
        let json = serde_json::to_string(&effect).unwrap();
        assert_eq!(
            serde_json::from_str::<CaptionTypewriter>(&json).unwrap(),
            effect
        );
    }
    for duration in [Time(1), Time(2), Time::from_millis(100), cue] {
        let old = CaptionTypewriter::preset(duration);
        let reveal = old.reveal_duration(duration).unwrap();
        assert_eq!(
            old,
            CaptionTypewriter::with_reveal_duration(duration, reveal).unwrap()
        );
    }
    assert!(CaptionTypewriter::with_reveal_duration(Time::ZERO, Time::ZERO).is_none());
    assert!(CaptionTypewriter::with_reveal_duration(cue, Time(-1)).is_none());
    assert!(CaptionTypewriter::with_reveal_duration(cue, cue + Time(1)).is_none());
}

#[test]
fn custom_phase_extra_keys_and_modified_base_are_never_silently_recognized_or_changed() {
    let cue = Time::from_millis(2000);
    let original = CaptionTypewriter::preset(cue);
    for change in 0..4 {
        let mut custom = original.clone();
        match change {
            0 => custom.reveal.shift(Time(-1)),
            1 => custom
                .reveal
                .opacity
                .set_at(Time::from_millis(100), 0.25, true),
            2 => custom.reveal.opacity.value = 0.5,
            _ => custom.reveal.opacity.keyframes[0].easing = Easing::Hold,
        }
        let before = serde_json::to_string(&custom).unwrap();
        assert_eq!(custom.reveal_duration(cue), None);
        assert_eq!(serde_json::to_string(&custom).unwrap(), before);
    }
    assert_eq!(
        original.reveal_duration(Time::from_millis(100)),
        None,
        "a reveal beyond a trimmed cue remains custom"
    );
}
