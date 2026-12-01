use super::*;
use ct_audio::silence::SilenceSettings;
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, Time};
use std::{
    cell::Cell,
    io::Write,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub(super) fn request() -> Request {
    Request {
        project: Arc::new(ct_model::Project::default()),
        settings: SilenceSettings {
            threshold_db: -40.0,
            window_frames: 4,
            minimum_frames: 4,
            keep_start_frames: 1,
            keep_end_frames: 1,
        },
        limits: Limits {
            max_frames: 48_000,
            max_candidates: 16,
        },
    }
}
fn time(frames: u64) -> Time {
    Time((frames as i64) * TICKS_PER_FRAME)
}

#[test]
fn literal_sample_membership_chunk_crossings_and_authored_final_end_are_exact() {
    let request = request();
    let end = Time(time(1002).ticks() + 123);
    assert_eq!(frames(end).unwrap(), 1003);
    let mut calls = Vec::new();
    let candidates = collect(&request, end, 1003, &|| false, |from, out| {
        calls.push(from);
        for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let n = from + i as u64;
            let value = if (8..12).contains(&n) || (484..488).contains(&n) {
                0.25
            } else {
                0.0
            };
            *frame = [value, -value];
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(calls, vec![0, 480, 960]);
    assert_eq!(
        candidates,
        vec![
            Candidate {
                quiet: time(0)..time(8),
                cut: time(1)..time(7)
            },
            Candidate {
                quiet: time(12)..time(484),
                cut: time(13)..time(483)
            },
            Candidate {
                quiet: time(488)..end,
                cut: time(489)..time(1002)
            }
        ]
    );
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.quiet.end <= end && candidate.cut.end <= end)
    );
}

#[test]
fn render_failure_nonfinite_candidate_overflow_and_cancel_publish_no_partial_result() {
    let mut request = request();
    request.limits.max_candidates = 0;
    assert!(matches!(
        collect(&request, time(4), 4, &|| false, |_, _| Ok(())),
        Err(Error::Limit)
    ));
    request.limits.max_candidates = 16;
    assert!(matches!(
        collect(&request, time(1000), 1000, &|| false, |from, out| {
            if from > 0 {
                Err(Error::Source("late damage".into()))
            } else {
                out.fill(0.0);
                out[8..16].fill(0.5); // completes one provisional quiet candidate
                Ok(())
            }
        }),
        Err(Error::Source(_))
    ));
    assert!(matches!(
        collect(&request, time(4), 4, &|| false, |_, out| {
            out[1] = f32::NAN;
            Ok(())
        }),
        Err(Error::Detector(SilenceError::NonFiniteSample))
    ));
    let cancelled = Cell::new(false);
    assert!(matches!(
        collect(&request, time(1000), 1000, &|| cancelled.get(), |_, _| {
            cancelled.set(true);
            Ok(())
        }),
        Err(Error::Cancelled)
    ));
}

fn media(path: PathBuf, id: u64) -> MediaItem {
    MediaItem {
        id: MediaId(id),
        path,
        name: format!("generated{id}"),
        cursor: None,
        info: MediaInfo {
            duration: time(48_000),
            container: "wav".into(),
            video: Vec::new(),
            audio: vec![ct_model::media::AudioStreamInfo {
                index: 0,
                sample_rate: 48_000,
                channels: 2,
                codec: "pcm_f32le".into(),
                bit_rate: None,
                title: None,
            }],
            file_size: 0,
            is_still_image: false,
        },
        provenance: None,
    }
}

fn project() -> Project {
    let mut project = Project::default();
    project.media.push(media("generated-only.wav".into(), 7));
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                time(48_000),
                ClipSource::Media {
                    media: MediaId(7),
                    video_stream: None,
                    audio_stream: Some(0),
                },
                Time::ZERO,
                Some(time(48_000)),
            ),
        )
        .unwrap();
    project
}

#[test]
fn pure_domain_rejects_invalid_bindings_unsupported_effects_extreme_clocks_and_budgets() {
    let base = project();
    assert_eq!(scope_end(&base).unwrap(), time(48_000));
    assert_eq!(audio_media(&base).unwrap(), vec![MediaId(7)]);
    let mut request = request();
    request.project = Arc::new(base.clone());
    request.validate().unwrap();
    let mut invalid = base.clone();
    invalid.timeline.tracks[0].clips[0].start = Time::MAX;
    assert!(matches!(scope_end(&invalid), Err(Error::Unsupported)));
    invalid = base.clone();
    invalid.timeline.tracks[0].muted = true;
    assert!(matches!(audio_media(&invalid), Err(Error::NoAudio)));
    invalid = base.clone();
    let duplicate = invalid.media[0].info.audio[0].clone();
    invalid.media[0].info.audio.push(duplicate);
    assert!(matches!(audio_media(&invalid), Err(Error::Unsupported)));
    invalid = base.clone();
    invalid.timeline.tracks[0].clips[0].source = ClipSource::Media {
        media: MediaId(7),
        video_stream: None,
        audio_stream: Some(3),
    };
    assert!(matches!(audio_media(&invalid), Err(Error::Unsupported)));
    invalid = base.clone();
    invalid.timeline.tracks[0].clips[0].audio.effects.normalize = Some(Default::default());
    // Wrapper measurement is now checked; out-of-domain wrapper targets still refuse.
    let leaf = invalid.timeline.tracks[0].clips[0].id;
    let wrapper = invalid.timeline.group_clips(&[leaf]).unwrap();
    let at = invalid.timeline.find(wrapper).unwrap();
    invalid.timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .normalize = Some(ct_model::audio::Normalize { peak_db: 1.0 });
    assert!(matches!(audio_media(&invalid), Err(Error::Unsupported)));
    invalid = base.clone();
    invalid.timeline.tracks[0].clips[0].cursor.click_sound =
        Some(ct_model::cursor_effects::ClickSound { volume: 3.0 });
    assert!(matches!(audio_media(&invalid), Err(Error::Unsupported)));
    invalid = base.clone();
    invalid.media[0].info.duration = Time::from_millis(601_000);
    assert!(audio_media(&invalid).is_err());
    invalid = base.clone();
    invalid.timeline.tracks[0].clips = vec![invalid.timeline.tracks[0].clips[0].clone(); 513];
    assert!(matches!(scope_end(&invalid), Err(Error::Limit)));
    request.limits.max_frames = 47_999;
    assert!(matches!(request.validate(), Err(Error::Limit)));
    let mut child = base.timeline.clone();
    for _ in 0..17 {
        let mut next = ct_model::Timeline::with_tracks(1);
        next.tracks[0].clips.push(Clip::new(
            Time::ZERO,
            time(48_000),
            ClipSource::Group(Box::new(ct_model::Group::new(child))),
            Time::ZERO,
            Some(time(48_000)),
        ));
        child = next;
    }
    invalid = base;
    invalid.timeline = child;
    assert!(matches!(scope_end(&invalid), Err(Error::Limit)));
}

struct Files {
    directory: PathBuf,
    paths: Vec<PathBuf>,
}
impl Files {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-composition-quiet-{}-{}-{stamp}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        Self {
            directory,
            paths: Vec::new(),
        }
    }
    fn wav(&mut self, name: &str, value: f32) -> PathBuf {
        use std::io::Write;
        let path = self.directory.join(name);
        let file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .unwrap();
        let mut file = std::io::BufWriter::new(file);
        let bytes = 48_000_u32 * 2 * 4;
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(36 + bytes).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt ").unwrap();
        file.write_all(&16_u32.to_le_bytes()).unwrap();
        file.write_all(&3_u16.to_le_bytes()).unwrap();
        file.write_all(&2_u16.to_le_bytes()).unwrap();
        file.write_all(&48_000_u32.to_le_bytes()).unwrap();
        file.write_all(&(48_000_u32 * 8).to_le_bytes()).unwrap();
        file.write_all(&8_u16.to_le_bytes()).unwrap();
        file.write_all(&32_u16.to_le_bytes()).unwrap();
        file.write_all(b"data").unwrap();
        file.write_all(&bytes.to_le_bytes()).unwrap();
        for _ in 0..48_000 {
            file.write_all(&value.to_le_bytes()).unwrap();
            file.write_all(&(-value).to_le_bytes()).unwrap();
        }
        file.flush().unwrap();
        drop(file);
        self.paths.push(path.clone());
        path
    }
}
impl Drop for Files {
    fn drop(&mut self) {
        for path in &self.paths {
            let _ = std::fs::remove_file(path);
        }
        let _ = std::fs::remove_dir(&self.directory);
    }
}

#[test]
fn generated_opposite_stereo_tracks_are_analyzed_after_their_actual_sum_and_sources_recheck() {
    let mut files = Files::new();
    let a = files.wav("a.wav", 0.125);
    let b = files.wav("b.wav", -0.125);
    let mut project = project();
    project.media[0].info.file_size = std::fs::metadata(&a).unwrap().len();
    project.media[0].path = a;
    let mut second = media(b.clone(), 8);
    second.info.file_size = std::fs::metadata(&b).unwrap().len();
    project.media.push(second);
    project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                time(48_000),
                ClipSource::Media {
                    media: MediaId(8),
                    video_stream: None,
                    audio_stream: Some(0),
                },
                Time::ZERO,
                Some(time(48_000)),
            ),
        )
        .unwrap();
    let mut request = request();
    request.project = Arc::new(project);
    request.settings.window_frames = 480;
    request.settings.minimum_frames = 4800;
    request.settings.keep_start_frames = 0;
    request.settings.keep_end_frames = 0;
    let result = analyze(&request, &|| false).unwrap();
    assert_eq!(result.rendered_frames, 48_000);
    assert_eq!(result.end, time(48_000));
    assert_eq!(
        result.candidates,
        vec![Candidate {
            quiet: Time::ZERO..time(48_000),
            cut: Time::ZERO..time(48_000)
        }]
    );
    assert_eq!(result.source_files.len(), 2);
    assert!(result.source_files.iter().all(SourceFile::current));
    let mut changed = (*request.project).clone();
    changed.timeline.tracks[1].volume = 0.5;
    request.project = Arc::new(changed);
    assert!(
        analyze(&request, &|| false).unwrap().candidates.is_empty(),
        "nonquiet residual after track gain must not be called silent"
    );
    std::fs::OpenOptions::new()
        .append(true)
        .open(&b)
        .unwrap()
        .write_all(b"changed")
        .unwrap();
    assert!(
        !result
            .source_files
            .iter()
            .find(|source| source.path == b)
            .unwrap()
            .current()
    );
}
