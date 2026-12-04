use ct_model::annotation::{AudioVisualizerSource, SpectrumBandCount};
use ct_model::effects::MotionBlur;
use ct_model::{
    Annotation, Clip, ClipSource, Easing, FrameRate, Group, MediaId, MediaItem, Project, Time,
};
use std::io::Write;

mod failure_artifacts {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/test_support/failure_artifacts.rs"
    ));
}
pub use failure_artifacts::FailureArtifacts;

pub const SIZE: [u32; 2] = [320, 120];

pub fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

pub struct Fixture {
    _directory: FailureArtifacts,
    pub path: std::path::PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let directory = FailureArtifacts::new("cinetake-spectrum-source-");
        let path = directory.path().join("generated-stereo.wav");
        let mut writer = std::io::BufWriter::new(std::fs::File::create_new(&path).unwrap());
        const RATE: u32 = 48_000;
        const DATA: u32 = RATE * 2 * 8;
        writer.write_all(b"RIFF").unwrap();
        writer.write_all(&(36 + DATA).to_le_bytes()).unwrap();
        writer.write_all(b"WAVEfmt ").unwrap();
        writer.write_all(&16_u32.to_le_bytes()).unwrap();
        writer.write_all(&3_u16.to_le_bytes()).unwrap();
        writer.write_all(&2_u16.to_le_bytes()).unwrap();
        writer.write_all(&RATE.to_le_bytes()).unwrap();
        writer.write_all(&(RATE * 8).to_le_bytes()).unwrap();
        writer.write_all(&8_u16.to_le_bytes()).unwrap();
        writer.write_all(&32_u16.to_le_bytes()).unwrap();
        writer.write_all(b"data").unwrap();
        writer.write_all(&DATA.to_le_bytes()).unwrap();
        for frame in 0..RATE * 2 {
            let phase = std::f64::consts::TAU * f64::from(frame) / 2048.0;
            let bins = if frame < RATE {
                [36.0, 84.0]
            } else {
                [211.0, 900.0]
            };
            for sample in [
                (0.25 * (bins[0] * phase).sin()) as f32,
                (0.0625 * (bins[1] * phase).sin()) as f32,
            ] {
                writer.write_all(&sample.to_le_bytes()).unwrap();
            }
        }
        writer.flush().unwrap();
        drop(writer);
        Self {
            _directory: directory,
            path,
        }
    }

    pub fn project(&self, bands: SpectrumBandCount) -> Project {
        let mut project = Project::default();
        project.settings.canvas = SIZE;
        project.settings.background = [0, 0, 0, 255];
        project.settings.frame_rate = FrameRate::new(30_000, 1001);
        let info = ct_media::probe(&self.path).unwrap();
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "Generated tones".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let mut local = ct_model::Timeline::with_tracks(2);
        local
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    ms(2000),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(stream),
                    },
                    Time::ZERO,
                    Some(ms(2000)),
                ),
            )
            .unwrap();
        let mut spectrum = Annotation::audio_spectrum();
        spectrum.size = [320.0, 100.0];
        spectrum.style.fill = Some([252, 0, 0, 255]);
        spectrum.spectrum_bands = bands;
        spectrum.audio_source = AudioVisualizerSource::TrackPreMaster(local.tracks[0].id);
        local
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    ms(2000),
                    ClipSource::Annotation(Box::new(spectrum)),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let mut group = Group::new(local);
        group.canvas = Some(SIZE);
        let mut moving = Clip::new(
            ms(500),
            ms(1000),
            ClipSource::Group(Box::new(group)),
            ms(400),
            Some(ms(2000)),
        );
        moving
            .transform
            .position
            .set_at(Time::ZERO, [-20.0, 0.0], true);
        moving
            .transform
            .position
            .set_at(ms(1000), [20.0, 0.0], true);
        for key in &mut moving.transform.position.keyframes {
            key.easing = Easing::Linear;
        }
        moving.effects.motion_blur = Some(MotionBlur {
            exposure: ms(900),
            include_camera: false,
            include_content: false,
        });
        project.timeline.insert_clip(0, moving).unwrap();
        project.timeline.add_marker(ms(1000), "Spectrum & motion");
        project.timeline.validate().unwrap();
        project.validate_media_references().unwrap();
        // Actual saved representation combines used-only motion and band settings.
        Project::from_json(&project.to_json(None).unwrap(), None).unwrap()
    }
}

pub fn set_bands(project: &mut Project, bands: SpectrumBandCount) {
    let ClipSource::Group(group) = &mut project.timeline.tracks[0].clips[0].source else {
        panic!("generated Group");
    };
    let ClipSource::Annotation(annotation) = &mut group.timeline.tracks[1].clips[0].source else {
        panic!("generated spectrum");
    };
    annotation.spectrum_bands = bands;
}

/// Literal interior row oracle. Generated left tone is FFT bin 36, fixed band16.
/// At local0.9/0.95s it fills the top lane at y30. The new display choices have
/// rectangles [164,196), [162,178), [161,169). Nine equal translations are
/// -16,-12,-8,-4,0,4,8,12,16 (plus2px at the second frame).
/// This does not call the production sampler, FFT reducer, draw or placement.
pub fn assert_row(rgba: &[u8], bands: SpectrumBandCount, shift: i32, blurred: bool) {
    assert_eq!(rgba.len(), (SIZE[0] * SIZE[1] * 4) as usize);
    let (left, right) = match bands {
        SpectrumBandCount::Eight => (164, 196),
        SpectrumBandCount::Sixteen => (162, 178),
        SpectrumBandCount::ThirtyTwo => (161, 169),
    };
    for x in 100..240 {
        let red = if blurred {
            [-16, -12, -8, -4, 0, 4, 8, 12, 16]
                .into_iter()
                .filter(|offset| (left + offset + shift..right + offset + shift).contains(&x))
                .count() as u8
                * 28
        } else if (left + shift..right + shift).contains(&x) {
            252
        } else {
            0
        };
        let at = ((30 * SIZE[0] as i32 + x) * 4) as usize;
        assert_eq!(
            &rgba[at..at + 4],
            &[red, 0, 0, 255],
            "literal top-lane occupancy at x{x}, bands={bands:?}, shift={shift}, blur={blurred}"
        );
        let gap = ((60 * SIZE[0] as i32 + x) * 4) as usize;
        assert_eq!(&rgba[gap..gap + 4], &[0, 0, 0, 255], "stereo gap x{x}");
    }
}
