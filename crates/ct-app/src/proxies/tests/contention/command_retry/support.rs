use super::*;

pub(super) struct AppOwner(pub EditorApp);

impl Drop for AppOwner {
    fn drop(&mut self) {
        self.0.proxies.cancel();
        if let Some(job) = self.0.proxies.job.take() {
            let _ = job.thread.join();
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Snapshot {
    project: Project,
    instance: u64,
    revision: u64,
    epoch: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    selected: Option<MediaId>,
    playhead: ct_model::Time,
    range: Option<(ct_model::Time, ct_model::Time)>,
}

impl Snapshot {
    pub(super) fn of(app: &EditorApp) -> Self {
        Self {
            project: app.root_project().clone(),
            instance: app.doc.instance_id(),
            revision: app.doc.editor.revision(),
            epoch: app.doc.editor.identity_epoch(),
            undo: app.doc.editor.undo_id(),
            redo: app.doc.editor.redo_id(),
            dirty: app.doc.is_dirty(),
            selected: app.state.selected_media,
            playhead: app.state.playhead,
            range: app.state.timeline.range,
        }
    }
}

pub(super) fn settle(app: &mut EditorApp, ctx: &egui::Context) {
    let deadline = Instant::now() + WAIT;
    while app.media.is_busy() || app.media.is_settling() {
        app.media.poll(ctx);
        assert!(Instant::now() < deadline, "actual Reload jobs must settle");
        std::thread::yield_now();
    }
}

pub(super) fn finish(app: &mut EditorApp, ctx: &egui::Context) {
    let deadline = Instant::now() + WAIT;
    loop {
        app.media.poll(ctx);
        app.proxies
            .poll(app.doc.instance_id(), &app.media, app.doc.root_project());
        if !app.proxies.busy() {
            break;
        }
        assert!(Instant::now() < deadline, "actual Generate job must retire");
        std::thread::yield_now();
    }
}

pub(super) fn waveform(value: u8) -> Result<ct_media::Waveform, String> {
    Ok(ct_media::Waveform {
        buckets_per_second: 100,
        peaks: vec![value; 100],
    })
}
