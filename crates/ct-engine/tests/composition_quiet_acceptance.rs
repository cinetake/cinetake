//! Literal generated mix positions, independent of detector output and user media.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ct_audio::silence::SilenceSettings;
use ct_engine::mixer::{CheckedMixer, OfflineMixer};
use ct_engine::silence_analysis::{Candidate, Limits, composition};
use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time, Timeline};

const RATE: u32 = 48_000;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

struct Fixture {
    directory: PathBuf,
    temp_root: PathBuf,
    files: Vec<(PathBuf, Vec<u8>)>,
}

impl Fixture {
    fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let temp_root = std::env::temp_dir().canonicalize().unwrap();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = temp_root.join(format!(
            "ct-composition-quiet-{}-{nonce}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let mut fixture = Self {
            directory,
            temp_root,
            files: Vec::new(),
        };
        fixture.wave("primary.wav", RATE * 4, |frame| {
            if (RATE..RATE * 3).contains(&frame) {
                0.0
            } else {
                0.25
            }
        });
        fixture.wave("insert.wav", RATE, |_| 0.25);
        fixture
    }

    fn wave(&mut self, name: &str, frames: u32, value: impl Fn(u32) -> f32) {
        let path = self.directory.join(name);
        let data_len = frames * 8;
        let mut bytes = Vec::with_capacity(data_len as usize + 44);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&3_u16.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&RATE.to_le_bytes());
        bytes.extend_from_slice(&(RATE * 8).to_le_bytes());
        bytes.extend_from_slice(&8_u16.to_le_bytes());
        bytes.extend_from_slice(&32_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for frame in 0..frames {
            let sample = value(frame);
            // Stereo opposition must not be mistaken for silence by averaging.
            bytes.extend_from_slice(&sample.to_le_bytes());
            bytes.extend_from_slice(&(-sample).to_le_bytes());
        }
        std::fs::write(&path, &bytes).unwrap();
        self.files.push((path, bytes));
    }

    fn project(&self) -> Project {
        let mut project = Project::default();
        project.timeline = Timeline::with_tracks(2);
        for (index, (path, _)) in self.files.iter().enumerate() {
            let info = ct_media::probe(path).unwrap();
            let stream = info.audio[0].index;
            let duration = info.duration;
            let media = MediaId(index as u64 + 1);
            project.media.push(MediaItem {
                id: media,
                name: format!("Generated mix {index}"),
                path: path.clone(),
                info,
                cursor: None,
                provenance: None,
            });
            project
                .timeline
                .insert_clip(
                    index,
                    Clip::new(
                        if index == 0 { Time::ZERO } else { ms(1500) },
                        duration,
                        ClipSource::Media {
                            media,
                            video_stream: None,
                            audio_stream: Some(stream),
                        },
                        Time::ZERO,
                        Some(duration),
                    ),
                )
                .unwrap();
        }
        project.timeline.validate().unwrap();
        project
    }

    fn unchanged(&self) {
        for (path, bytes) in &self.files {
            assert_eq!(&std::fs::read(path).unwrap(), bytes);
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let actual = self.directory.canonicalize().unwrap();
        assert_eq!(actual.parent(), Some(self.temp_root.as_path()));
        assert!(
            actual
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("ct-composition-quiet-")
        );
        std::fs::remove_dir_all(actual).unwrap();
    }
}

fn request(project: Project) -> composition::Request {
    composition::Request {
        project: Arc::new(project),
        settings: SilenceSettings {
            threshold_db: -40.0,
            window_frames: 480,
            minimum_frames: 9600,
            keep_start_frames: 4800,
            keep_end_frames: 4800,
        },
        limits: Limits {
            max_frames: u64::from(RATE) * 600,
            max_candidates: 10_000,
        },
    }
}

#[test]
fn literal_two_source_mix_and_checked_output_agree_on_every_frame() {
    let fixture = Fixture::new();
    let project = Arc::new(fixture.project());
    let mut checked = CheckedMixer::new(Arc::clone(&project)).unwrap();
    let mut ordinary = OfflineMixer::new(Arc::clone(&project), RATE);
    for start in (0..RATE * 4).step_by(480) {
        let mut guarded = vec![0.0; 960];
        let mut control = vec![0.0; 960];
        checked
            .render_interruptible(u64::from(start), &mut guarded, || false)
            .unwrap();
        ordinary.render(Time::from_samples(i64::from(start), RATE), &mut control);
        assert_eq!(guarded, control);
        for (offset, sample) in guarded.as_chunks::<2>().0.iter().enumerate() {
            let frame = start + offset as u32;
            let sound =
                frame < RATE || (RATE * 3 / 2..RATE * 5 / 2).contains(&frame) || frame >= RATE * 3;
            let value = if sound { 0.25 } else { 0.0 };
            assert_eq!(*sample, [value, -value], "literal frame {frame}");
        }
    }
    assert_eq!(checked.position(), u64::from(RATE) * 4);
    let report = composition::analyze(&request((*project).clone()), &|| false).unwrap();
    assert_eq!(report.end, ms(4000));
    assert_eq!(report.rendered_frames, u64::from(RATE) * 4);
    assert_eq!(
        report.candidates,
        vec![
            Candidate {
                quiet: ms(1000)..ms(1500),
                cut: ms(1100)..ms(1400)
            },
            Candidate {
                quiet: ms(2500)..ms(3000),
                cut: ms(2600)..ms(2900)
            },
        ]
    );
    assert!(report.source_files.iter().all(|source| source.current()));
    fixture.unchanged();
}

#[test]
fn mute_changes_the_literal_mix_but_missing_audio_is_not_accepted_as_quiet() {
    let fixture = Fixture::new();
    let mut project = fixture.project();
    project.timeline.tracks[1].muted = true;
    assert_eq!(
        composition::audio_media(&project).unwrap(),
        vec![MediaId(1)]
    );
    let report = composition::analyze(&request(project.clone()), &|| false).unwrap();
    assert_eq!(
        report.candidates,
        vec![Candidate {
            quiet: ms(1000)..ms(3000),
            cut: ms(1100)..ms(2900)
        },]
    );
    project.timeline.tracks[1].muted = false;
    project.media[1].path = fixture.directory.join("missing-generated-audio.wav");
    assert!(composition::analyze(&request(project), &|| false).is_err());
    fixture.unchanged();
}

#[test]
fn no_audio_and_oversized_declared_source_refuse_before_mixing() {
    let fixture = Fixture::new();
    let mut project = fixture.project();
    for track in &mut project.timeline.tracks {
        track.muted = true;
    }
    assert!(composition::analyze(&request(project), &|| false).is_err());
    let mut project = fixture.project();
    project.media[0].info.duration = ms(600_001);
    assert!(request(project).validate().is_err());
    fixture.unchanged();
}
