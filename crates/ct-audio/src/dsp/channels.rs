//! A clip's channel mapping ([`ChannelMode`]) on interleaved stereo.
//!
//! Sources reach the mixer as stereo: a mono file is decoded onto both channels at
//! full level (every mode then plays it unchanged), and a file with more channels is
//! mixed down to left and right by the decoder first. The mapping works on that pair
//! and keeps no state, so it never depends on how a stream is cut into chunks.

use ct_model::audio::ChannelMode;

/// Applies `mode` to interleaved stereo `frames` in place.
pub fn map_channels(mode: ChannelMode, frames: &mut [f32]) {
    let frames = frames.as_chunks_mut::<2>().0;
    match mode {
        ChannelMode::Stereo => {}
        ChannelMode::LeftToBoth => frames.iter_mut().for_each(|f| f[1] = f[0]),
        ChannelMode::RightToBoth => frames.iter_mut().for_each(|f| f[0] = f[1]),
        ChannelMode::MonoSum => frames.iter_mut().for_each(|f| {
            let mono = 0.5 * (f[0] + f[1]);
            *f = [mono, mono];
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: [f32; 6] = [0.5, -0.25, 0.0, 1.0, -1.0, -0.5];

    fn mapped(mode: ChannelMode) -> Vec<f32> {
        let mut frames = INPUT.to_vec();
        map_channels(mode, &mut frames);
        frames
    }

    #[test]
    fn left_or_right_plays_on_both_channels() {
        assert_eq!(mapped(ChannelMode::Stereo), INPUT);
        assert_eq!(
            mapped(ChannelMode::LeftToBoth),
            [0.5, 0.5, 0.0, 0.0, -1.0, -1.0]
        );
        assert_eq!(
            mapped(ChannelMode::RightToBoth),
            [-0.25, -0.25, 1.0, 1.0, -0.5, -0.5]
        );
    }

    #[test]
    fn mono_sum_averages_both_channels() {
        assert_eq!(
            mapped(ChannelMode::MonoSum),
            [0.125, 0.125, 0.5, 0.5, -0.75, -0.75]
        );
        // A mono source (both channels alike) stays as it is in every mode.
        let mono = [0.3, 0.3, -0.7, -0.7];
        for mode in ChannelMode::ALL {
            let mut frames = mono;
            map_channels(mode, &mut frames);
            assert_eq!(frames, mono, "{mode:?}");
        }
    }
}
