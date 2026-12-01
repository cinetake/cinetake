//! Independent display reduction; raw FFT and shared raster are deliberate reuse.
use ct_audio::spectrum::SpectrumAnalyzer;

pub struct Signal {
    pub peak: [f32; 2],
    pub window: ct_draw::WaveformWindow,
    pub spectrum: Option<ct_draw::SpectrumDisplay>,
}

impl Signal {
    pub fn dominant(&self) -> [usize; 2] {
        self.spectrum.unwrap().map(|bands| {
            bands
                .into_iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| a.total_cmp(b))
                .unwrap()
                .0
        })
    }
}

pub fn reduce(pcm: &[f32]) -> Signal {
    const BLOCK: usize = 480 * 2;
    let count = pcm.len() / BLOCK;
    assert_eq!(count * BLOCK, pcm.len());
    let retained = count.min(100);
    let mut window = [ct_draw::WaveformBucket::default(); 100];
    for (index, block) in pcm
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .skip(count - retained)
        .enumerate()
    {
        let mut envelope = ct_draw::WaveformBucket {
            min: [f32::INFINITY; 2],
            max: [f32::NEG_INFINITY; 2],
        };
        for stereo in block.as_chunks::<2>().0 {
            for (channel, sample) in stereo.iter().enumerate() {
                assert!(sample.is_finite());
                envelope.min[channel] = envelope.min[channel].min(*sample);
                envelope.max[channel] = envelope.max[channel].max(*sample);
            }
        }
        window[100 - retained + index] = envelope;
    }
    let last = window[99];
    let peak = std::array::from_fn(|channel| last.min[channel].abs().max(last.max[channel].abs()));
    let mut analyzer = SpectrumAnalyzer::new();
    let mut spectrum = None;
    for block in pcm.chunks(137 * 2) {
        analyzer
            .push(block, |frame| {
                const EDGES: [usize; 33] = [
                    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 17, 21, 26, 32, 40, 50, 62, 77, 96,
                    119, 148, 184, 228, 284, 352, 437, 543, 674, 836, 1025,
                ];
                spectrum = Some(std::array::from_fn(|channel| {
                    std::array::from_fn(|band| {
                        let amplitude = frame.amplitudes[channel][EDGES[band]..EDGES[band + 1]]
                            .iter()
                            .copied()
                            .fold(0.0_f64, f64::max);
                        let code = if amplitude == 0.0 {
                            0
                        } else {
                            let position =
                                ((20.0 * amplitude.log10() + 96.0) / 120.0).clamp(0.0, 1.0);
                            1 + (position * 65_534.0).round() as u16
                        };
                        f32::from(code) / 65_535.0
                    })
                }));
            })
            .unwrap();
    }
    Signal {
        peak,
        window,
        spectrum,
    }
}
