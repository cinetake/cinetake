//! Runtime-only representation selection shared by the bin and timeline players.
use super::EditorApp;
use ct_engine::preview_sources::{PreviewEvent, PreviewFailure};

impl EditorApp {
    pub(crate) fn sync_preview_proxies(&mut self, ctx: &egui::Context) {
        self.proxies
            .poll(self.doc.instance_id(), &self.media, self.doc.root_project());
        if !self.hold_automatic_proxies() && self.proxies.automatic_waiting() > 0 {
            let repaint = ctx.clone();
            self.proxies.dispatch_automatic(
                self.doc.instance_id(),
                &self.media,
                self.doc.root_project(),
                std::sync::Arc::new(move || repaint.request_repaint()),
            );
        }
        if self.proxies.needs_maintenance() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        self.player.set_preview_sources(self.proxies.sources());
        if let Some(preview) = &mut self.preview {
            let proxy = self
                .media
                .get(preview.media)
                .and_then(|entry| entry.info.as_ref())
                .and_then(|info| info.video.first())
                .and_then(|video| self.proxies.proxy(preview.media, video.index));
            if let Err(error) = preview.player_mut().set_preview_source(proxy) {
                log::warn!("preview source rejected: {error:?}");
            }
        }
    }

    /// Whether opt-in automatic proxy work must wait now. It yields to capture
    /// (the recorder dialog, its region picker, a running recording or a
    /// narration take): a running automatic job is preempted, so no background
    /// conversion competes with the capture, and its candidate waits again. It
    /// also waits while the proxy batch picker prepares explicit work. Explicit
    /// Generate, Remove and batches are never held. Cheap and idempotent; frames
    /// that the recording bar or region picker own call it before returning early.
    pub(crate) fn hold_automatic_proxies(&mut self) -> bool {
        let capture = self.is_recorder_open() || self.state.narration.is_recording();
        if capture {
            self.proxies.preempt_automatic();
        }
        capture || self.state.proxy_batch.is_open()
    }

    /// Opt-in automatic preview proxy for one media item that ordinary import
    /// adoption just added to the project. Returns whether it now waits.
    ///
    /// Only heavy videos qualify (see [`crate::proxies::is_heavy_video`]), so
    /// audio-only media and stills never do. Image sequences enter the project
    /// as finished copies without import adoption, and narrations are adopted
    /// separately. Recordings placed by the recorder are excluded on purpose:
    /// their take stays owned by the recording handoff until placement and its
    /// checkpoint, and a background FFV1 conversion right after a take would
    /// compete with the next capture (ordinary candidates yield to capture, see
    /// [`Self::hold_automatic_proxies`]). The same rules as for explicit Generate
    /// apply otherwise: the disk cache must be enabled, the job reuses the
    /// default profile, single native owner, cache budget and epoch, and a ready
    /// proxy or earlier outcome for the source (or an alias) is never repeated.
    pub(crate) fn queue_automatic_proxy(&mut self, id: ct_model::MediaId) -> bool {
        if !self.settings.performance.auto_preview_proxies
            || !self
                .doc
                .root_project()
                .media(id)
                .is_some_and(|item| crate::proxies::is_heavy_video(&item.info))
        {
            return false;
        }
        self.proxies.queue_automatic(
            self.doc.instance_id(),
            &self.media,
            self.doc.root_project(),
            id,
        )
    }

    pub(crate) fn poll_preview_proxy_events(&mut self) {
        let mut events = Vec::new();
        while let Some(event) = self.player.take_preview_event() {
            events.push(event);
        }
        if let Some(preview) = &mut self.preview {
            while let Some(event) = preview.player_mut().take_preview_event() {
                events.push(event);
            }
        }
        for PreviewEvent::ProxyFallback { source, reason, .. } in events {
            let (PreviewFailure::Open(detail)
            | PreviewFailure::Decode(detail)
            | PreviewFailure::Freeze(detail)) = reason;
            if self.proxies.reject(&source, &detail) {
                self.notify(ct_i18n::tr!("proxy-error", error = detail), true);
            }
        }
    }
}
