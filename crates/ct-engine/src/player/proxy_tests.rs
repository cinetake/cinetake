use super::*;
use crate::preview_sources::PreviewProxy;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::ffmpeg_tools;
#[path = "../../tests/preview_proxy/fixture.rs"]
mod fixture;

#[test]
fn source_switch_discards_late_exact_frames_and_never_seeks_original_audio() {
    let fixture = fixture::Fixture::new();
    let (binding, _) = fixture.proxy(0);
    let mut player = MediaPlayer::open(&fixture.source, &fixture.info, None, || {});
    fixture::wait(|| {
        player.update();
        player.current_frame().is_some()
    });
    let previous = player.generation;
    let (sender, receiver) = unbounded();
    player.audio_tx = Some(sender);
    player.set_preview_source(Some(binding)).unwrap();
    assert!(player.generation > previous);
    player.next = Some(QueuedFrame {
        generation: previous,
        exact: true,
        due: Time::ZERO,
        frame: VideoFrame {
            pts: Time::from_millis(999),
            width: 1,
            height: 1,
            rgba: vec![255, 0, 255, 255],
        },
    });
    player.update();
    assert!(
        player
            .current_frame()
            .is_none_or(|(frame, _)| frame.pts != Time::from_millis(999))
    );
    fixture::wait(|| {
        player.update();
        player.current_frame().is_some()
    });
    assert_eq!(player.current_frame().unwrap().0.width, 1280);
    assert!(receiver.is_empty());
    assert_eq!(player.position(), Time::ZERO);
}

struct Held {
    release: Sender<()>,
    finish: Sender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.release.send(());
        let _ = self.finish.send(());
        if let Some(thread) = self.thread.take() {
            thread.join().expect("test player owner");
        }
    }
}

#[test]
fn switching_video_returns_while_old_native_owner_still_retains_its_reader_lease() {
    let fixture = fixture::Fixture::new();
    let (_, index) = fixture.proxy(0);
    let lease = Arc::new(());
    let weak = Arc::downgrade(&lease);
    let binding = PreviewProxy::new(
        fixture.source.clone(),
        fixture.info.clone(),
        0,
        fixture.path("proxy-0.mkv"),
        index,
        lease,
    )
    .unwrap();
    let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
    let (switch_tx, switch_rx) = crossbeam_channel::bounded(1);
    let (switched_tx, switched_rx) = crossbeam_channel::bounded(1);
    let (closing_tx, closing_rx) = crossbeam_channel::bounded(1);
    let (release_tx, release_rx) = crossbeam_channel::unbounded();
    let (finish_tx, finish_rx) = crossbeam_channel::unbounded();
    let closed = Arc::new(AtomicBool::new(false));
    let thread_closed = closed.clone();
    let path = fixture.source.clone();
    let info = fixture.info.clone();
    // Construct the player on its owner thread: AudioOutput is not Send on all hosts.
    let thread = std::thread::spawn(move || {
        let mut player = MediaPlayer::open(&path, &info, None, || {});
        player.set_preview_source(Some(binding.clone())).unwrap();
        let held = VideoWorker::holding_proxy(binding, release_rx, closing_tx, thread_closed);
        drop(player.video.replace(held));
        ready_tx.send(()).unwrap();
        switch_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        player.set_preview_source(None).unwrap();
        switched_tx.send(()).unwrap();
        let _ = finish_rx.recv_timeout(Duration::from_secs(10));
    });
    let held = Held {
        release: release_tx,
        finish: finish_tx,
        thread: Some(thread),
    };
    ready_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    switch_tx.send(()).unwrap();
    switched_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("video-only setter must not join its old decoder");
    closing_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(!closed.load(Ordering::SeqCst));
    assert!(
        weak.upgrade().is_some(),
        "retiring native decoder keeps the cache lease"
    );
    held.release.send(()).unwrap();
    fixture::wait(|| closed.load(Ordering::SeqCst));
    assert!(
        weak.upgrade().is_none(),
        "last native owner releases the lease"
    );
    drop(held);
}
