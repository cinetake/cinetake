//! Actual filmstrip decoding follows the explicitly refreshed media generation.
use super::*;
use crate::media_library::reload_tests::fixture::{
    Files, Harness, assert_color, restore_stamp, stamp,
};

struct Worker {
    cache: Option<FilmstripCache>,
    results: Sender<Completed>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    fn new(ctx: Context) -> Self {
        let (jobs, receiver) = bounded(MAX_PENDING);
        let (results, receive) = bounded(MAX_RESULTS);
        let cache = FilmstripCache::from_channels(ctx.clone(), jobs, receive);
        let stop = cache.stop.clone();
        let sender = results.clone();
        let thread = std::thread::spawn(move || worker::run(receiver, sender, ctx, stop));
        Self {
            cache: Some(cache),
            results,
            thread: Some(thread),
        }
    }

    fn tile(&mut self, source: &Source, rgba: [u8; 4]) -> egui::TextureId {
        let cache = self.cache.as_mut().unwrap();
        cache.begin_frame();
        assert!(
            cache.request(source, Time::ZERO).is_none(),
            "a changed generation cannot reuse the old tile"
        );
        let result = cache
            .results
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        assert_color(
            result.frame.as_ref().expect("generated BMP was decoded"),
            rgba,
        );
        self.results.send(result).unwrap();
        cache.begin_frame();
        let texture = cache.request(source, Time::ZERO).unwrap();
        cache.end_frame();
        texture.id()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cache.take(); // Stop and close the actual worker queue before joining.
        if let Some(thread) = self.thread.take() {
            let result = thread.join();
            if !std::thread::panicking() {
                result.unwrap();
            }
        }
    }
}

#[test]
fn accepted_source_generation_reopens_real_filmstrip_pixels_without_clearing_other_keys() {
    let files = Files::new();
    let project = files.project();
    let mut h = Harness::new(&files.config);
    h.library.reset_for(&project);
    h.run();
    let entry = h.library.get(MediaId(3)).unwrap();
    let old = Source {
        media: entry.id,
        generation: entry.generation(),
        path: entry.path.clone(),
        stream: 0,
        rotation: 0,
    };
    let mut filmstrip = Worker::new(h.ctx.clone());
    let old_tile = filmstrip.tile(&old, [255, 0, 0, 255]);
    // One queued tile is published only after the worker closes its idle decoder.
    let original = stamp(&files.image);
    files.write_image([0, 0, 255]);
    restore_stamp(&files.image, original);
    h.library.reload_path(&project, &files.image);
    h.run();
    let entry = h.library.get(MediaId(3)).unwrap();
    let new = Source {
        generation: entry.generation(),
        ..old.clone()
    };
    let changed = old.generation != new.generation;
    let new_tile = if changed {
        Some(filmstrip.tile(&new, [0, 0, 255, 255]))
    } else {
        None
    };
    let old_still_keyed = filmstrip
        .cache
        .as_mut()
        .unwrap()
        .request(&old, Time::ZERO)
        .unwrap()
        .id();
    drop(filmstrip); // Generated source readers finish before assertions and files.
    assert!(
        changed,
        "the media refresh must advance the filmstrip source generation"
    );
    assert_ne!(new_tile.unwrap(), old_tile);
    assert_eq!(
        old_still_keyed, old_tile,
        "source keys stay distinct without a global filmstrip clear"
    );
}
