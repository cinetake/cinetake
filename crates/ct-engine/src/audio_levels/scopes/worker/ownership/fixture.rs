use super::*;

pub(super) const WAIT: Duration = Duration::from_secs(5);

pub(super) struct Fixture {
    pub owner: Arc<ScopeManifest>,
    pub points: Vec<(Vec<ClipId>, ClipId)>,
}

impl Fixture {
    pub fn one_nested() -> Self {
        let mut project = Project::default();
        let mut child = Timeline::with_tracks(1);
        let track = child.tracks[0].id;
        let annotation = add(&mut child, Binding::TrackPreMaster(track));
        let group = wrap(&mut project.timeline, child);
        Self {
            owner: manifest(Arc::new(project)),
            points: vec![(vec![group], annotation)],
        }
    }

    pub fn sharing() -> Self {
        let mut project = Project::default();
        let track = project.timeline.tracks[0].id;
        let composition = add(&mut project.timeline, Binding::Composition);
        let root = add(&mut project.timeline, Binding::TrackPreMaster(track));
        let mut child = Timeline::with_tracks(2);
        let a = child.tracks[0].id;
        let b = child.tracks[1].id;
        let first = add(&mut child, Binding::TrackPreMaster(a));
        let second = add(&mut child, Binding::TrackPreMaster(b));
        let group = wrap(&mut project.timeline, child);
        let mut sibling = Timeline::with_tracks(1);
        let sibling_track = sibling.tracks[0].id;
        assert_eq!(a, sibling_track);
        let third = add(&mut sibling, Binding::TrackPreMaster(sibling_track));
        let sibling_group = wrap(&mut project.timeline, sibling);
        Self {
            owner: manifest(Arc::new(project)),
            points: vec![
                (vec![], composition),
                (vec![], root),
                (vec![group], first),
                (vec![group], second),
                (vec![sibling_group], third),
            ],
        }
    }

    pub fn requests<'a>(&self, owner: &'a ScopeManifest, count: usize) -> Vec<ResolvedSource<'a>> {
        requests(owner, &self.points, count)
    }
}

pub(super) fn manifest(project: Arc<Project>) -> Arc<ScopeManifest> {
    Arc::new(ScopeManifest::new(project, ScopeLimits::default()).unwrap())
}

pub(super) fn requests<'a>(
    owner: &'a ScopeManifest,
    points: &[(Vec<ClipId>, ClipId)],
    count: usize,
) -> Vec<ResolvedSource<'a>> {
    points
        .iter()
        .map(
            |(path, id)| match owner.request(path, *id, time(count)).unwrap() {
                ScopedRequest::Source(source) => source,
                ScopedRequest::Unbound => panic!("test annotation must have an admitted source"),
            },
        )
        .collect()
}

pub(super) fn time(count: usize) -> Time {
    Time::from_samples((count * BUCKET_FRAMES) as i64, SAMPLE_RATE)
}

pub(super) fn count(at: Time) -> usize {
    at.to_samples(SAMPLE_RATE).max(0) as usize / BUCKET_FRAMES
}

pub(super) fn ready(worker: &ScopedWorker, request: &ResolvedSource<'_>) -> StereoPeak {
    let deadline = Instant::now() + WAIT;
    loop {
        match worker.lookup(request) {
            ScopedLookup::Ready(value) => return value,
            ScopedLookup::Failed(error) => panic!("unexpected worker failure: {error:?}"),
            ScopedLookup::Pending => {}
        }
        assert!(
            Instant::now() < deadline,
            "worker did not publish the requested prefix"
        );
        std::thread::yield_now();
    }
}

pub(super) fn finished(worker: &ScopedWorker) {
    worker.stop();
    until(|| worker.is_finished(), "actor did not finish after stop");
}

pub(super) fn until(mut predicate: impl FnMut() -> bool, message: &str) {
    let deadline = Instant::now() + WAIT;
    while !predicate() {
        assert!(Instant::now() < deadline, "{message}");
        std::thread::yield_now();
    }
}

fn add(timeline: &mut Timeline, binding: Binding) -> ClipId {
    let mut annotation = Annotation::audio_level_bars();
    annotation.audio_source = binding;
    let index = timeline.tracks.len();
    timeline.add_track(index);
    timeline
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
        .unwrap()
}

fn wrap(timeline: &mut Timeline, child: Timeline) -> ClipId {
    let index = timeline.tracks.len();
    timeline.add_track(index);
    timeline
        .insert_clip(
            index,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(10.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(10.0)),
            ),
        )
        .unwrap()
}
