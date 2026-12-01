use super::*;
use ct_model::audio::{Compressor, Ducking};

pub(super) struct Spec {
    pub path: Vec<ClipId>,
    pub annotation: ClipId,
    pub track: TrackId,
}
impl Spec {
    pub(super) fn key(&self) -> SourceKey {
        SourceKey::LocalTrack {
            scope: self.path.clone(),
            track: self.track,
        }
    }
}

pub(super) struct Case {
    pub project: Arc<Project>,
    pub locals: [Project; 2],
    pub specs: [Spec; 2],
    modes: [PayloadMode; 2],
}

impl Case {
    pub(super) fn manifest(&self, count: usize) -> Arc<ScopeManifest> {
        let bytes = count
            * self
                .modes
                .iter()
                .map(|mode| mode.bucket_bytes())
                .sum::<usize>();
        Arc::new(
            ScopeManifest::new(
                self.project.clone(),
                ScopeLimits {
                    evaluator_bytes: bytes,
                    mirror_bytes: bytes,
                    ..ScopeLimits::default()
                },
            )
            .unwrap(),
        )
    }
    pub(super) fn request<'a>(
        &self,
        manifest: &'a ScopeManifest,
        index: usize,
        outer: Time,
    ) -> ResolvedSource<'a> {
        let spec = &self.specs[index];
        let ScopedRequest::Source(request) = manifest
            .request(&spec.path, spec.annotation, outer)
            .unwrap()
        else {
            panic!("declared generated source")
        };
        request
    }
    // Only for the non-frozen fixture: local A=outer+0.4, local B=outer-0.9.
    pub(super) fn at_count<'a>(
        &self,
        manifest: &'a ScopeManifest,
        index: usize,
        count: usize,
    ) -> ResolvedSource<'a> {
        let offset = if index == 0 { -400 } else { 900 };
        self.request(
            manifest,
            index,
            at_bucket_end(count) + Time::from_millis(offset),
        )
    }
    pub(super) fn references(&self, counts: [usize; 2]) -> [Vec<SpectrumSnapshot>; 2] {
        std::array::from_fn(|index| {
            oracle::expected(&bus_pcm(
                Arc::new(self.locals[index].clone()),
                self.specs[index].track,
                counts[index],
            ))
        })
    }
    pub(super) fn change_first_gain(&mut self, gain: f32) {
        self.locals[0].timeline.tracks[0].volume = gain;
        let root = Arc::make_mut(&mut self.project);
        let mut timeline = &mut root.timeline;
        for id in &self.specs[0].path {
            let place = timeline.find(*id).unwrap();
            let ClipSource::Group(group) =
                &mut timeline.tracks[place.track].clips[place.index].source
            else {
                panic!("group fixture")
            };
            timeline = &mut group.timeline;
        }
        timeline.tracks[0].volume = gain;
        root.timeline.validate().unwrap();
    }
}

pub(super) fn case(fixture: &Fixture, modes: [PayloadMode; 2], frozen: bool) -> Case {
    let mut descendant = fixture.project();
    descendant.timeline.tracks[0].clips[0]
        .audio
        .effects
        .compressor = Some(Compressor {
        threshold_db: -18.0,
        ratio: 10.0,
        attack_ms: 1.0,
        release_ms: 1_800.0,
        makeup_db: 0.0,
        knee_db: 0.0,
    });
    let mut first = support::wrap(descendant);
    first.timeline.tracks[0].volume = 0.5;
    first.timeline.tracks[0].ducking = Some(Ducking {
        depth_db: 12.0,
        threshold_db: -50.0,
        attack_ms: 25.0,
        release_ms: 500.0,
    });
    first
        .timeline
        .insert_clip(1, fixture.project().timeline.tracks[0].clips[0].clone())
        .unwrap();
    let mut second = fixture.project();
    second.timeline.tracks[0].volume = 0.25;
    second
        .timeline
        .insert_clip(1, fixture.project().timeline.tracks[0].clips[0].clone())
        .unwrap();
    let mut locals = [first, second];
    let annotations: [ClipId; 2] = std::array::from_fn(|index| {
        let owner = &mut locals[index];
        let target = owner.timeline.tracks[0].id;
        let mut annotation = match modes[index] {
            PayloadMode::Peaks => Annotation::audio_level_bars(),
            PayloadMode::Waveform => Annotation::audio_waveform(),
            PayloadMode::Spectrum => Annotation::audio_spectrum(),
        };
        annotation.audio_source = Binding::TrackPreMaster(target);
        let row = owner.timeline.tracks.len();
        owner.timeline.add_track(row);
        owner
            .timeline
            .insert_clip(
                row,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(3.0),
                    ClipSource::Annotation(Box::new(annotation)),
                    Time::from_seconds(7.0),
                    None,
                ),
            )
            .unwrap()
    });
    assert_eq!(
        locals[0].timeline.tracks[0].id,
        locals[1].timeline.tracks[0].id
    );
    assert_eq!(annotations[0], annotations[1]);
    let mut root = fixture.project();
    root.timeline = Timeline::with_tracks(2);
    let specs = std::array::from_fn(|index| {
        let mut middle = Timeline::with_tracks(1);
        let (inner_in, inner_speed) = if index == 0 { (400, 2.0) } else { (100, 0.5) };
        let inner = group(
            &mut middle,
            0,
            locals[index].timeline.clone(),
            200,
            inner_in,
            inner_speed,
        );
        let (start, source_in, speed) = if index == 0 {
            if frozen {
                (0, 1_100, 0.0)
            } else {
                (0, 200, 0.5)
            }
        } else {
            (1_000, 200, 2.0)
        };
        let outer = group(&mut root.timeline, index, middle, start, source_in, speed);
        Spec {
            path: vec![outer, inner],
            annotation: annotations[index],
            track: locals[index].timeline.tracks[0].id,
        }
    });
    root.timeline.validate().unwrap();
    root.validate_media_references().unwrap();
    Case {
        project: Arc::new(root),
        locals,
        specs,
        modes,
    }
}

fn group(
    timeline: &mut Timeline,
    row: usize,
    child: Timeline,
    start: i64,
    source_in: i64,
    speed: f64,
) -> ClipId {
    let mut clip = Clip::new(
        Time::from_millis(start),
        Time::from_seconds(3.0),
        ClipSource::Group(Box::new(Group::new(child))),
        Time::from_millis(source_in),
        Some(Time::from_seconds(10.0)),
    );
    clip.speed = Speed::from_factor(speed);
    timeline.insert_clip(row, clip).unwrap()
}

pub(super) fn bus_pcm(project: Arc<Project>, track: TrackId, count: usize) -> Vec<f32> {
    project.timeline.validate().unwrap();
    project.validate_media_references().unwrap();
    let mut bus = TrackBusMixer::new(project, RATE, track).unwrap();
    let mut output = vec![f32::NAN; count * BUCKET * 2];
    for start in (0..count * BUCKET).step_by(137) {
        let end = (start + 137).min(count * BUCKET);
        bus.render_interruptible(start as u64, &mut output[start * 2..end * 2], || false)
            .unwrap();
    }
    assert_eq!(bus.position(), (count * BUCKET) as u64);
    output
}

pub(super) fn cleanup(fixture: Fixture, path: &std::path::Path) {
    let directory = path.parent().unwrap().to_path_buf();
    drop(fixture);
    assert!(
        !path.exists(),
        "native owners must release the generated file"
    );
    assert!(!directory.exists(), "generated directory must be removed");
}
