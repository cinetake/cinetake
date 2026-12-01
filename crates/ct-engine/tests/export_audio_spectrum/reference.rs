//! Independent mixer pulls and display reduction, using the tested raw FFT only.
use super::*;
use ct_audio::spectrum::SpectrumAnalyzer;

pub struct Reference {
    pub window: ct_draw::WaveformWindow,
    pub peak: [f32; 2],
    pub spectrum: Option<ct_draw::SpectrumDisplay>,
}

pub fn reference(project: &Project, at: Time) -> Reference {
    let count = at.to_samples(RATE).max(0) as usize / BUCKET;
    from_pcm(&reference_pcm(
        Arc::new(project.clone()),
        0,
        count * BUCKET,
        137,
    ))
}

pub fn from_pcm(pcm: &[f32]) -> Reference {
    let count = pcm.len() / (BUCKET * 2);
    assert_eq!(pcm.len(), count * BUCKET * 2);
    let mut window = [ct_draw::WaveformBucket::default(); 100];
    let from = count.saturating_sub(100);
    let retained = count - from;
    for (index, bucket) in pcm
        .as_chunks::<{ BUCKET * 2 }>()
        .0
        .iter()
        .skip(from)
        .enumerate()
    {
        let mut envelope = ct_draw::WaveformBucket {
            min: [f32::INFINITY; 2],
            max: [f32::NEG_INFINITY; 2],
        };
        for stereo in bucket.as_chunks::<2>().0 {
            for (channel, &sample) in stereo.iter().enumerate() {
                assert!(sample.is_finite());
                envelope.min[channel] = envelope.min[channel].min(sample);
                envelope.max[channel] = envelope.max[channel].max(sample);
            }
        }
        window[100 - retained + index] = envelope;
    }
    let peak = peaks(pcm).last().copied().unwrap_or([0.0; 2]);
    let mut analyzer = SpectrumAnalyzer::new();
    let mut spectrum = None;
    for chunk in pcm.chunks(137 * 2) {
        analyzer
            .push(chunk, |frame| {
                // Frozen display-band boundaries, independent of engine reduction.
                const EDGES: [usize; 33] = [
                    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 17, 21, 26, 32, 40, 50, 62, 77, 96,
                    119, 148, 184, 228, 284, 352, 437, 543, 674, 836, 1025,
                ];
                spectrum = Some(std::array::from_fn(|channel| {
                    std::array::from_fn(|band| {
                        let maximum = frame.amplitudes[channel][EDGES[band]..EDGES[band + 1]]
                            .iter()
                            .copied()
                            .fold(0.0_f64, f64::max);
                        let code = if maximum == 0.0 {
                            0_u16
                        } else {
                            let db = 20.0 * maximum.log10();
                            if db <= -96.0 {
                                1
                            } else if db >= 24.0 {
                                65_535
                            } else {
                                1 + (((db + 96.0) / 120.0) * 65_534.0).round() as u16
                            }
                        };
                        f32::from(code) / 65_535.0
                    })
                }));
            })
            .unwrap();
    }
    Reference {
        window,
        peak,
        spectrum,
    }
}

pub fn expected(project: &Project, at: Time, gpu: &GpuContext) -> Vec<u8> {
    let signal = reference(project, at);
    let mut cache = SceneCache::new();
    let scene = build_scene_with_options(
        project,
        at,
        1.0,
        &mut cache,
        |_| None,
        SceneOptions {
            audio_levels: Some(signal.peak),
            audio_waveform: Some(&signal.window),
            audio_spectrum: signal.spectrum.as_ref(),
            ..Default::default()
        },
    );
    let target = RenderTarget::new(&gpu.device, project.settings.canvas);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    compositor.render(&scene, &target);
    let pixels = target.read_rgba(&gpu.device, &gpu.queue);
    // Only the spectrum occupies these upper rows. Bars/waveform below cannot
    // make a missing spectrum pass as a nonempty reference.
    let visible = pixels.as_chunks::<4>().0[..160 * 75]
        .iter()
        .any(|pixel| pixel[0] > 20);
    if signal
        .spectrum
        .is_some_and(|bands| bands.iter().flatten().any(|&height| height > 0.1))
    {
        assert!(visible, "reference must visibly contain a spectrum");
    } else {
        assert!(
            !visible,
            "warm-up/complete silence must not invent spectrum pixels"
        );
    }
    pixels
}

pub fn same(actual: &[u8], expected: &[u8], context: &str) {
    assert_eq!(actual.len(), expected.len(), "{context}: size");
    let mismatch = actual
        .iter()
        .zip(expected)
        .position(|(left, right)| left != right);
    assert!(
        mismatch.is_none(),
        "{context}: first different byte {mismatch:?}"
    );
}
