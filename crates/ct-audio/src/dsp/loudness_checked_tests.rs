use super::*;

#[test]
fn checked_meter_matches_normal_for_signal_silence_and_short_valid_audio() {
    for frames in [4800, 96_000] {
        for amplitude in [0.0, 0.08] {
            let samples: Vec<_> = (0..frames)
                .flat_map(|frame| [(frame as f32 * 0.05).sin() * amplitude; 2])
                .collect();
            let mut ordinary = LoudnessMeter::new(2, 48_000);
            let mut checked = LoudnessMeter::new_checked(2, 48_000).unwrap();
            for block in samples.chunks(960) {
                ordinary.add(block);
                checked.add_checked(block).unwrap();
            }
            assert_eq!(checked.loudness_checked().unwrap(), ordinary.loudness());
        }
    }
}

#[test]
fn checked_meter_exposes_initialization_input_and_actual_meter_faults() {
    assert!(LoudnessMeter::new_checked(0, 48_000).is_err());
    assert!(LoudnessMeter::new_checked(2, 0).is_err());
    let mut meter = LoudnessMeter::new_checked(2, 48_000).unwrap();
    assert!(meter.add_checked(&[0.0]).is_err());
    assert!(meter.add_checked(&[f32::NAN, 0.0]).is_err());
    assert!(meter.add_checked(&[0.0, f32::INFINITY]).is_err());
    // This real pinned-library mode cannot answer integrated loudness. It must
    // return its actual InvalidMode error instead of the ordinary None fallback.
    meter.meter = Some(EbuR128::new(2, 48_000, Mode::M).unwrap());
    assert!(meter.loudness_checked().is_err());
    meter.meter = None;
    assert!(meter.add_checked(&[0.0; 2]).is_err());
    assert!(meter.loudness_checked().is_err());
}
