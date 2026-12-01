//! Exact metadata does not make explicitly replaced bytes the same cached source.
use super::*;
pub(crate) mod fixture;
use fixture::{Files, Harness, assert_color, restore_stamp, stamp};

fn generations(h: &Harness) -> [u64; 4] {
    [1, 2, 3, 4].map(|id| h.library.get(MediaId(id)).unwrap().generation())
}

#[test]
fn a_path_outside_the_project_does_not_retire_or_queue_any_assets() {
    let files = Files::new();
    let project = files.project();
    let mut h = Harness::new(&files.config);
    h.library.reset_for(&project);
    h.run();
    let before = generations(&h);
    h.library.reload_path(
        &project,
        &files.wave.with_file_name("not-in-the-project.wav"),
    );
    assert_eq!(generations(&h), before);
    assert!(h.run().is_empty());
    assert_eq!(
        h.library
            .get(MediaId(1))
            .unwrap()
            .waveform
            .as_ref()
            .unwrap()
            .peaks,
        vec![32; 100]
    );
}

#[test]
fn equal_stamp_waveform_reload_updates_exact_path_aliases_and_rejects_old_results() {
    let files = Files::new();
    let project = files.project();
    let mut h = Harness::new(&files.config);
    h.library.reset_for(&project);
    h.run();
    let before = generations(&h);
    let unrelated = h
        .library
        .get(MediaId(3))
        .unwrap()
        .thumbnail
        .as_ref()
        .unwrap()
        .id();
    for id in [1, 2] {
        assert_eq!(
            h.library
                .get(MediaId(id))
                .unwrap()
                .waveform
                .as_ref()
                .unwrap()
                .peaks,
            vec![32; 100]
        );
    }
    let old_stamp = stamp(&files.wave);
    files.write_wave(-0.03125);
    restore_stamp(&files.wave, old_stamp);
    assert_eq!(ct_media::probe(&files.wave).unwrap(), project.media[0].info);
    h.library.reload_path(&project, &files.wave);
    let after = generations(&h);
    for id in [1_u64, 2] {
        assert_ne!(after[id as usize - 1], before[id as usize - 1]);
        assert!(
            h.library
                .get(MediaId(id))
                .unwrap()
                .stream_waveforms
                .is_empty()
        );
        assert!(h.library.get(MediaId(id)).unwrap().waveform.is_none());
        h.inject(
            before[id as usize - 1],
            JobResult::Waveform(
                MediaId(id),
                0,
                Ok(Waveform {
                    buckets_per_second: 100,
                    peaks: vec![99; 100],
                }),
            ),
        );
        h.inject(
            before[id as usize - 1],
            JobResult::Waveform(MediaId(id), 0, Err("obsolete error".into())),
        );
        assert!(h.library.get(MediaId(id)).unwrap().waveform.is_none());
    }
    assert_eq!(&after[2..], &before[2..]);
    assert_eq!(
        h.library
            .get(MediaId(3))
            .unwrap()
            .thumbnail
            .as_ref()
            .unwrap()
            .id(),
        unrelated
    );
    assert!(h.run().is_empty());
    for id in [1, 2] {
        assert_eq!(
            h.library
                .get(MediaId(id))
                .unwrap()
                .waveform
                .as_ref()
                .unwrap()
                .peaks,
            vec![8; 100]
        );
    }
    // A new independent owner reads the new persistent revision, not the old stamp.
    let reopened = crate::media_cache::MediaCache::default();
    reopened.configure(Some(files.config.clone()));
    let waveform = reopened
        .waveform(&files.wave, 0, 100, || panic!("fresh disk hit"))
        .unwrap();
    assert_eq!(waveform.peaks, vec![8; 100]);
}

#[test]
fn equal_stamp_thumbnail_reload_rejects_old_success_and_failure_before_fresh_pixels() {
    let files = Files::new();
    let project = files.project();
    let mut h = Harness::new(&files.config);
    h.library.reset_for(&project);
    for frame in h.run() {
        assert_color(&frame, [255, 0, 0, 255]);
    }
    let before = generations(&h);
    let old_stamp = stamp(&files.image);
    files.write_image([0, 0, 255]);
    restore_stamp(&files.image, old_stamp);
    assert_eq!(
        ct_media::probe(&files.image).unwrap(),
        project.media[2].info
    );
    h.library.reload_path(&project, &files.image);
    let after = generations(&h);
    assert_eq!(&after[..2], &before[..2]);
    for id in [3_u64, 4] {
        assert_ne!(after[id as usize - 1], before[id as usize - 1]);
        h.inject(
            before[id as usize - 1],
            JobResult::Thumbnail(MediaId(id), Err("obsolete error".into())),
        );
        h.inject(
            before[id as usize - 1],
            JobResult::Thumbnail(
                MediaId(id),
                Ok(VideoFrame {
                    width: 4,
                    height: 2,
                    pts: Time::ZERO,
                    rgba: [255, 0, 0, 255].repeat(8),
                }),
            ),
        );
        let entry = h.library.get(MediaId(id)).unwrap();
        assert!(
            entry.thumbnail_pending,
            "old failure cannot settle the new request"
        );
        assert!(
            entry.thumbnail.is_none(),
            "old success cannot supply new pixels"
        );
    }
    let frames = h.run();
    assert_eq!(frames.len(), 2);
    for frame in frames {
        assert_color(&frame, [0, 0, 255, 255]);
    }
    for id in [3, 4] {
        let entry = h.library.get(MediaId(id)).unwrap();
        assert!(!entry.thumbnail_pending && entry.thumbnail.is_some());
    }
    let reopened = crate::media_cache::MediaCache::default();
    reopened.configure(Some(files.config.clone()));
    let frame = reopened
        .thumbnail_stream(&files.image, Some(0), Time::ZERO, [320, 180], || {
            panic!("fresh thumbnail disk hit")
        })
        .unwrap();
    assert_color(&frame, [0, 0, 255, 255]);
}
