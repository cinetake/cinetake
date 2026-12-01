//! Same-stamp replacement through the real dialog refreshes measurements and waveform assets.
use super::*;
use ct_app::media_replace;
use ct_engine::audio_analysis::{AnalysisKey, AudioAnalysis};
use ct_model::{Time, audio::Normalize};

#[path = "source_reload/wav.rs"]
mod wav;

pub fn flow() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("generated-same-source.wav");
    wav::write(&source, 0.125);
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let cache_config = ct_app::media_cache::CacheConfig {
        directory: directory.path().join("owned-cache"),
        max_bytes: 1024 * 1024,
    };
    app(&mut h)
        .media
        .configure_cache(Some(cache_config.clone()));
    app(&mut h).import_files(vec![source.clone()]);
    run_until(&mut h, |a| {
        !a.media.is_busy() && !a.project().media.is_empty()
    });
    let media = app(&mut h).project().media[0].id;
    let stream = app(&mut h).project().media[0].info.audio[0].index;
    run_until(&mut h, |a| {
        a.media
            .get(media)
            .is_some_and(|item| item.stream_waveform(stream).is_some())
    });
    let (old_generation, old_waveform) = {
        let entry = app(&mut h).media.get(media).unwrap();
        (
            entry.generation(),
            entry.stream_waveform(stream).unwrap().clone(),
        )
    };
    let old_disk = ct_app::media_cache::MediaCache::default();
    old_disk.configure(Some(cache_config.clone()));
    assert_eq!(
        old_disk
            .waveform(&source, stream, 100, || panic!(
                "old waveform was not persisted"
            ))
            .unwrap(),
        *old_waveform
    );
    let clip = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    app(&mut h).edit("Generated normalization fixture", |project| {
        let location = project.timeline.find(clip).unwrap();
        project.timeline.tracks[location.track].clips[location.index]
            .audio
            .effects
            .normalize = Some(Normalize { peak_db: -12.0 });
        Ok(())
    });
    let key = {
        let project = app(&mut h).project();
        AnalysisKey::of(project, project.timeline.clip(clip).unwrap()).unwrap()
    };
    let previous = app(&mut h).player.audio_analysis().clone();
    assert_eq!(previous.get_blocking(&key).peak, 0.125);
    // The old properties implementation read this process cache. Keep a real
    // stale entry so the new selected-context row cannot accidentally pass.
    assert_eq!(AudioAnalysis::shared().get_blocking(&key).peak, 0.125);
    h.run_idle();
    h.get_by_label_contains("-18.1 dBFS").scroll_to_me();
    h.run_idle();
    assert!(app(&mut h).preview.is_none());
    assert!(!app(&mut h).player.is_playing());
    let before = app(&mut h).root_project().clone();
    let serialized = before.to_json(None).unwrap();
    let history = (
        app(&mut h).doc.editor.undo_id(),
        app(&mut h).doc.editor.revision(),
        app(&mut h).doc.is_dirty(),
    );
    // Waveform completion and blocking measurements above have closed their
    // readers. There is no output device, playback, or level-rendering demand.
    wav::replace_preserving_stamp(&source, -0.03125);
    wav::assert_negative(&source);
    let fresh_waveform = ct_media::waveform(
        &source,
        Some(stream),
        100,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    assert_ne!(
        *old_waveform, fresh_waveform,
        "the generated waveform must change"
    );
    assert_eq!(ct_media::probe(&source).unwrap(), before.media[0].info);
    let ctx = h.ctx.clone();
    media_replace::begin(&ctx, app(&mut h), media, source.clone());
    run_until(&mut h, |a| !a.state.media_replace.is_busy());
    h.get_by_label("Keep the current cursor data").click();
    h.run_idle();
    h.get_by_label("Apply replacement").click();
    run_until(&mut h, |a| !a.state.media_replace.is_open());
    // Establish current measured readiness separately from model acceptance;
    // the existing completion notice is not a native-worker acknowledgement.
    run_until(&mut h, |a| a.player.audio_analysis().get(&key).is_some());
    let current = app(&mut h).player.audio_analysis().get(&key).unwrap().peak;
    assert_eq!(current, 0.03125);
    assert_eq!(previous.get(&key).unwrap().peak, 0.125);
    assert_eq!(AudioAnalysis::shared().get(&key).unwrap().peak, 0.125);
    // Observe an asset publication independently of analysis readiness. The
    // completion notice alone does not acknowledge either asynchronous worker.
    run_until(&mut h, |a| {
        a.media
            .get(media)
            .is_some_and(|entry| entry.stream_waveform(stream).is_some())
    });
    let entry = app(&mut h).media.get(media).unwrap();
    assert_ne!(
        entry.generation(),
        old_generation,
        "accepted same-stamp bytes retire old assets"
    );
    assert_eq!(**entry.stream_waveform(stream).unwrap(), fresh_waveform);
    assert_eq!(**entry.waveform.as_ref().unwrap(), fresh_waveform);
    // A separate cache owner must see the same fresh persisted data after actual
    // publication; computing it here would hide missing refresh-ticket wiring.
    let reopened = ct_app::media_cache::MediaCache::default();
    reopened.configure(Some(cache_config));
    assert_eq!(
        reopened
            .waveform(&source, stream, 100, || panic!(
                "fresh waveform was not persisted"
            ))
            .unwrap(),
        fresh_waveform
    );
    h.run_idle();
    h.get_by_label_contains("-30.1 dBFS").scroll_to_me();
    h.run_idle();
    assert!(h.query_by_label_contains("-18.1 dBFS").is_none());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(
        app(&mut h).root_project().to_json(None).unwrap(),
        serialized
    );
    assert_eq!(
        (
            app(&mut h).doc.editor.undo_id(),
            app(&mut h).doc.editor.revision(),
            app(&mut h).doc.is_dirty()
        ),
        history
    );
    // No screenshot: the existing dialog and measurement row are exercised
    // directly. Current waveform data after real worker publication, generation
    // changes and a fresh persistent-cache read are asserted above; no new visual
    // layout, physical playback or native-window acceptance is claimed.
}
