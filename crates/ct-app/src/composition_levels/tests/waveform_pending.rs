use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

#[test]
fn pending_waveform_keeps_one_pass_snapshot_and_schedules_paused_repaint() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    let id = add_bars(&mut project);
    super::waveform::change_kind(&mut project, id, true);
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
    // Release before Running's stop observation, including failed assertions.
    let release = Release(Some(release));
    owner.0.sync(&project, scope(), 1);
    let ctx = egui::Context::default();
    let early = support::at_bucket_end(1);
    owner.0.status_at(&ctx, early, false);
    entered
        .recv_timeout(Duration::from_secs(30))
        .expect("first complete publication");
    owner.0.begin_frame();
    let late = support::at_bucket_end(100);
    let pending = owner.0.status_at(&ctx, late, false);
    assert_eq!(pending, Status::Pending);
    assert!(pending.waveform().is_none() && pending.levels().is_none());
    let ready = owner.0.status_at(&ctx, early, false);
    assert!(
        ready.waveform().is_some(),
        "ready cached early signed data remains accessible"
    );
    assert_eq!(ready.levels(), Some([0.125, 0.03125]));
    let mut output = ctx.run_ui(Default::default(), |ui| {
        assert_eq!(owner.0.status_at(ui.ctx(), late, false), Status::Pending);
    });
    output.textures_delta.clear();
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay <= Duration::from_millis(40)
    );
    drop(release);
    let (completed, _) = super::waveform::window(&mut owner, late);
    assert!(completed[0].min[0] < 0.0 && completed[0].max[0] > 0.0);
}
