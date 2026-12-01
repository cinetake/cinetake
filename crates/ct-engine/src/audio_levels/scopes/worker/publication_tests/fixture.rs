use super::*;

const WAIT: Duration = Duration::from_secs(5);

pub(super) fn manifest(modes: &[PayloadMode], cap: usize) -> Arc<ScopeManifest> {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(modes.len());
    for (index, &mode) in modes.iter().enumerate() {
        let mut annotation = match mode {
            PayloadMode::Peaks => Annotation::audio_level_bars(),
            PayloadMode::Waveform => Annotation::audio_waveform(),
            PayloadMode::Spectrum => Annotation::audio_spectrum(),
        };
        annotation.audio_source =
            AudioVisualizerSource::TrackPreMaster(project.timeline.tracks[index].id);
        project
            .timeline
            .insert_clip(
                index,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(10.0),
                    ClipSource::Annotation(Box::new(annotation)),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
    }
    let bytes = cap * modes.iter().map(|mode| mode.bucket_bytes()).sum::<usize>();
    Arc::new(
        ScopeManifest::new(
            Arc::new(project),
            super::super::super::ScopeLimits {
                evaluator_bytes: bytes,
                mirror_bytes: bytes,
                ..Default::default()
            },
        )
        .unwrap(),
    )
}

pub(super) fn request(owner: &ScopeManifest, index: usize, count: usize) -> ResolvedSource<'_> {
    let annotation = owner.project().timeline.tracks[index].clips[0].id;
    match owner.request(&[], annotation, at(count)).unwrap() {
        super::super::super::ScopedRequest::Source(request) => request,
        super::super::super::ScopedRequest::Unbound => panic!("fixture source is bound"),
    }
}

fn at(count: usize) -> Time {
    Time::from_samples((count * 480) as i64, 48_000)
}

pub(super) fn bucket(source: usize, count: usize) -> SpectrumBucket {
    let source_value = (source + 1) as f32;
    let time = count as f32 / 4096.0;
    SpectrumBucket {
        envelope: StereoEnvelope {
            min: [-source_value / 4.0 - time, -source_value / 8.0 - time / 2.0],
            max: [source_value / 2.0 + time, source_value / 4.0 + time / 2.0],
        },
        bands: if count < 5 {
            SpectrumBands::default()
        } else {
            SpectrumBands(std::array::from_fn(|channel| {
                std::array::from_fn(|band| {
                    ((source + 1) * 1000 + count * 10 + channel * 300 + band) as u16
                })
            }))
        },
    }
}

pub(super) fn window(source: usize, count: usize) -> EnvelopeWindow {
    let mut expected = [StereoEnvelope::default(); WINDOW_BUCKETS];
    let start = count.saturating_sub(WINDOW_BUCKETS);
    let offset = WINDOW_BUCKETS - (count - start);
    for (slot, count) in expected[offset..].iter_mut().zip(start + 1..=count) {
        *slot = bucket(source, count).envelope;
    }
    expected
}

#[derive(Debug)]
pub(super) struct Visit {
    pub source: usize,
    pub from: usize,
    pub target: usize,
    release: crossbeam_channel::Sender<()>,
}

impl Visit {
    pub fn release(self) {
        let _ = self.release.try_send(());
    }
}

struct Control {
    released: AtomicBool,
    gates: Mutex<Vec<crossbeam_channel::Sender<()>>>,
    factories: Mutex<Vec<usize>>,
    failure: Option<(usize, usize)>,
    stepped: bool,
}

struct Fake {
    source: usize,
    completed: usize,
    mode: PayloadMode,
    control: Arc<Control>,
    visits: crossbeam_channel::Sender<Visit>,
}

impl Evaluation for Fake {
    fn evaluate(&mut self, at: Time, stop: &dyn Fn() -> bool) -> Result<StereoPeak, LevelError> {
        let target = at.to_samples(48_000) as usize / 480;
        assert!(target > self.completed);
        let (release, wait) = crossbeam_channel::bounded(1);
        {
            let mut gates = self.control.gates.lock().unwrap();
            if self.control.released.load(Ordering::Acquire) || !self.control.stepped {
                let _ = release.try_send(());
            } else {
                gates.push(release.clone());
            }
        }
        let _ = self.visits.send(Visit {
            source: self.source,
            from: self.completed,
            target,
            release,
        });
        if wait.recv_timeout(WAIT).is_err()
            || stop()
            || self.control.released.load(Ordering::Acquire)
        {
            return Err(LevelError::Interrupted);
        }
        if let Some((source, count)) = self.control.failure
            && source == self.source
            && target > count
        {
            self.completed = count;
            return Err(LevelError::NonFiniteSamples);
        }
        self.completed = target;
        Ok(bucket(self.source, target).envelope.peak())
    }

    fn cached(&self, at: Time) -> Option<StereoPeak> {
        let count = at.to_samples(48_000) as usize / 480;
        (count > 0 && count <= self.completed).then(|| bucket(self.source, count).envelope.peak())
    }

    fn cached_envelope(&self, at: Time) -> Option<StereoEnvelope> {
        let count = at.to_samples(48_000) as usize / 480;
        (self.mode.supports_waveform() && count > 0 && count <= self.completed)
            .then(|| bucket(self.source, count).envelope)
    }

    fn cached_spectrum_bucket(&self, at: Time) -> Option<SpectrumBucket> {
        let count = at.to_samples(48_000) as usize / 480;
        (self.mode == PayloadMode::Spectrum && count > 0 && count <= self.completed)
            .then(|| bucket(self.source, count))
    }

    fn completed_buckets(&self) -> usize {
        self.completed
    }
}

pub(super) struct Harness {
    pub worker: ScopedWorker,
    control: Arc<Control>,
    visits: crossbeam_channel::Receiver<Visit>,
    pub repaints: crossbeam_channel::Receiver<()>,
}

impl Harness {
    pub fn new(owner: Arc<ScopeManifest>, stepped: bool, failure: Option<(usize, usize)>) -> Self {
        let control = Arc::new(Control {
            released: AtomicBool::new(false),
            gates: Mutex::new(Vec::new()),
            factories: Mutex::new(vec![0; owner.sources().len()]),
            failure,
            stepped,
        });
        let (visits_tx, visits) = crossbeam_channel::unbounded();
        let (paint, repaints) = crossbeam_channel::unbounded();
        let factory_control = control.clone();
        let worker = ScopedWorker::start_using(
            owner,
            Arc::new(move || {
                let _ = paint.send(());
            }),
            move |owner, key, _context| {
                let source = owner
                    .sources()
                    .iter()
                    .position(|entry| entry.key == key)
                    .unwrap();
                factory_control.factories.lock().unwrap()[source] += 1;
                Ok(Box::new(Fake {
                    source,
                    completed: 0,
                    mode: owner.sources()[source].config.mode,
                    control: factory_control.clone(),
                    visits: visits_tx.clone(),
                }))
            },
        )
        .unwrap();
        Self {
            worker,
            control,
            visits,
            repaints,
        }
    }

    pub fn visit(&self) -> Visit {
        self.visits
            .recv_timeout(WAIT)
            .expect("actual actor must enter requested fake evaluation")
    }

    pub fn demand(&self) -> Vec<Option<(usize, usize)>> {
        self.worker
            .shared
            .lock()
            .demand
            .iter()
            .map(|value| value.map(|d| (d.visible, d.horizon)))
            .collect()
    }

    pub fn factories(&self) -> Vec<usize> {
        self.control.factories.lock().unwrap().clone()
    }

    pub fn finish(&self) {
        self.worker.stop();
        self.control.released.store(true, Ordering::Release);
        for gate in self.control.gates.lock().unwrap().drain(..) {
            let _ = gate.try_send(());
        }
        let deadline = Instant::now() + WAIT;
        while !self.worker.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        if !std::thread::panicking() {
            assert!(
                self.worker.is_finished(),
                "fake actor must exit after all gates are released"
            );
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.finish();
    }
}

pub(super) fn settled<T>(mut lookup: impl FnMut() -> ScopedLookup<T>) -> ScopedLookup<T> {
    let deadline = Instant::now() + WAIT;
    loop {
        let result = lookup();
        if !matches!(result, ScopedLookup::Pending) {
            return result;
        }
        assert!(Instant::now() < deadline, "lookup remained Pending");
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub(super) fn ready<T>(lookup: impl FnMut() -> ScopedLookup<T>) -> T {
    match settled(lookup) {
        ScopedLookup::Ready(value) => value,
        ScopedLookup::Failed(error) => panic!("unexpected worker failure: {error:?}"),
        ScopedLookup::Pending => unreachable!(),
    }
}
