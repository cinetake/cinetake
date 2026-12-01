//! Held publication proves Pending cannot borrow old spectral pixels.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

#[test]
fn pending_spectrum_has_no_old_image_and_keeps_one_pass_paused_repaint() {
    let fixture = spectrum_fixture::ToneFixture::new(2, false);
    let mut project = fixture.project();
    super::spectrum::add_spectrum(&mut project);
    let (entered_tx, entered) = mpsc::sync_channel(1);
    let (release, release_rx) = mpsc::sync_channel(1);
    let once = AtomicBool::new(false);
    let release_rx = std::sync::Mutex::new(release_rx);
    let mut owner = Running(CompositionLevels::with_repaint(Arc::new(move || {
        if !once.swap(true, Ordering::SeqCst) {
            let _ = entered_tx.send(());
            let _ = release_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(30));
        }
    })));
    struct Release(Option<mpsc::SyncSender<()>>);
    impl Drop for Release {
        fn drop(&mut self) {
            if let Some(tx) = self.0.take() {
                let _ = tx.try_send(());
            }
        }
    }
    let release = Release(Some(release));
    owner.0.sync(&project, scope(), 1);
    let ctx = egui::Context::default();
    let early = support::at_bucket_end(5);
    owner.0.status_at(&ctx, early, false);
    entered
        .recv_timeout(Duration::from_secs(30))
        .expect("first publication");
    owner.0.begin_frame();
    let late = support::at_bucket_end(120);
    let pending = owner.0.status_at(&ctx, late, false);
    assert_eq!(pending, Status::Pending);
    assert!(
        pending.spectrum().is_none() && pending.waveform().is_none() && pending.levels().is_none()
    );
    let early_ready = owner.0.status_at(&ctx, early, false);
    assert!(
        early_ready.spectrum().is_some(),
        "completed earlier spectrum remains available"
    );
    assert!(early_ready.waveform().is_some() && early_ready.levels().is_some());
    let mut output = ctx.run_ui(Default::default(), |ui| {
        assert_eq!(owner.0.status_at(ui.ctx(), late, false), Status::Pending);
    });
    output.textures_delta.clear();
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay <= Duration::from_millis(40)
    );
    drop(release);
    let completed = super::spectrum::ready(&mut owner, late);
    assert_ne!(completed.spectrum(), early_ready.spectrum());
}
