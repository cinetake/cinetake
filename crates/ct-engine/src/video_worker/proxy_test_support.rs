use super::*;

impl VideoWorker {
    /// A test-owned closing decoder keeps its lease until explicitly released.
    pub(crate) fn holding_proxy(
        proxy: PreviewProxy,
        release: Receiver<()>,
        closing: Sender<()>,
        closed: Arc<AtomicBool>,
    ) -> Self {
        let (commands, input) = unbounded();
        let (_, frames) = bounded(1);
        let (_, errors) = unbounded();
        let (_, proxy_failures) = bounded(1);
        let thread = std::thread::spawn(move || {
            let lease = proxy;
            while !matches!(input.recv(), Ok(Cmd::Quit) | Err(_)) {}
            let _ = closing.send(());
            let _ = release.recv_timeout(Duration::from_secs(10));
            drop(lease);
            closed.store(true, Ordering::SeqCst);
        });
        Self {
            commands,
            frames: Some(frames),
            errors,
            proxy_failures,
            keyframes: Arc::new(AtomicBool::new(false)),
            thread: Some(thread),
        }
    }
}
