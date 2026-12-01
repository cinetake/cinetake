//! Generated click feedback lives in output time, outside every media pitch shifter.
//! Source events are immutable; cuts select occurrences through half-open intervals.
use ct_audio::dsp;
use ct_model::cursor::{Click, CursorTrack, MouseButton};
use ct_model::{Clip, ClipSource, Project, Speed, Time, Timeline, TrackId, timeline::AudioProps};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

const LENGTH: Time = Time::from_millis(25);

pub(crate) mod checked;

#[derive(Clone)]
struct Clock {
    start: Time,
    duration: Time,
    source_in: Time,
    speed: Speed,
    audio: AudioProps,
    volume: f32,
}
impl Clock {
    fn source_time(&self, t: Time) -> Time {
        self.source_in + self.speed.source_len(t - self.start)
    }
    fn timeline_time(&self, t: Time) -> Option<Time> {
        self.speed
            .timeline_len(t - self.source_in)
            .map(|dt| self.start + dt)
    }
}
fn root_time(mut t: Time, clocks: &[Clock]) -> Option<Time> {
    for clock in clocks.iter().rev() {
        t = clock.timeline_time(t)?;
    }
    Some(t)
}

struct Segment {
    path: PathBuf,
    stream: usize,
    route: Vec<TrackId>,
    clocks: Vec<Clock>,
    span: (Time, Time),
    volume: f32,
    next: Option<usize>,
}
impl Segment {
    fn source_time(&self, mut t: Time) -> Time {
        for clock in &self.clocks {
            t = clock.source_time(t);
        }
        t
    }
    fn gain(&self, mut t: Time) -> f32 {
        let mut gain = self.volume;
        for clock in &self.clocks {
            gain *= clock.volume.max(0.0)
                * dsp::clip_gain(
                    &clock.audio,
                    clock.duration,
                    (t - clock.start).clamp(Time::ZERO, clock.duration),
                );
            t = clock.source_time(t);
        }
        gain
    }
}

struct Event {
    at: Time,
    button: MouseButton,
    segment: usize,
}
#[derive(Default)]
pub(crate) struct ClickAudio {
    logs: HashMap<PathBuf, Arc<Vec<Click>>>,
    segments: Vec<Segment>,
    events: Vec<Event>,
    prepared: bool,
}

impl ClickAudio {
    pub(crate) fn invalidate(&mut self) {
        self.prepared = false;
    }

    fn prepare(&mut self, project: &Project) {
        self.segments.clear();
        self.events.clear();
        collect(
            project,
            &project.timeline,
            &[],
            &[],
            (Time(i64::MIN), Time(i64::MAX)),
            &mut self.segments,
        );
        self.logs
            .retain(|path, _| self.segments.iter().any(|segment| &segment.path == path));
        // Adjacent pieces on one source clock carry a short sound across a no-op
        // split. A unique continuation across a transparent group boundary also
        // qualifies; ambiguous overlapping copies remain independent instances.
        let mut starts = HashMap::<_, Vec<usize>>::new();
        for (index, segment) in self.segments.iter().enumerate() {
            starts
                .entry((
                    segment.path.clone(),
                    segment.stream,
                    segment.span.0,
                    segment.source_time(segment.span.0),
                ))
                .or_default()
                .push(index);
        }
        for index in 0..self.segments.len() {
            let segment = &self.segments[index];
            let key = (
                segment.path.clone(),
                segment.stream,
                segment.span.1,
                segment.source_time(segment.span.1),
            );
            let next = starts.get(&key).and_then(|candidates| {
                let same: Vec<_> = candidates
                    .iter()
                    .copied()
                    .filter(|candidate| self.segments[*candidate].route == segment.route)
                    .collect();
                if same.len() == 1 {
                    same.first().copied()
                } else if candidates.len() == 1 {
                    candidates.first().copied()
                } else {
                    None
                }
            });
            self.segments[index].next = next;
        }
        for (index, segment) in self.segments.iter().enumerate() {
            let clicks = self.logs.entry(segment.path.clone()).or_insert_with(|| {
                Arc::new(
                    CursorTrack::load_clicks(&segment.path).unwrap_or_else(|error| {
                        log::warn!("click feedback {}: {error}", segment.path.display());
                        Vec::new()
                    }),
                )
            });
            let from = segment.source_time(segment.span.0);
            let to = segment.source_time(segment.span.1);
            let first = clicks.partition_point(|click| click.t < from);
            for click in clicks[first..].iter().take_while(|click| click.t < to) {
                if let Some(at) = root_time(click.t, &segment.clocks)
                    && segment.span.0 <= at
                    && at < segment.span.1
                {
                    self.events.push(Event {
                        at,
                        button: click.button,
                        segment: index,
                    });
                }
            }
        }
        self.events.sort_by_key(|event| event.at);
        self.prepared = true;
    }

    pub(crate) fn mix(&mut self, project: &Project, start: i64, rate: u32, out: &mut [f32]) {
        if !self.prepared {
            self.prepare(project);
        }
        let end = start + (out.len() / 2) as i64;
        let length = LENGTH.to_samples(rate);
        let first = self.events.partition_point(|event| {
            crate::mixer::nearest_sample(event.at, rate) + length <= start
        });
        for event in &self.events[first..] {
            let onset = crate::mixer::nearest_sample(event.at, rate);
            if onset >= end {
                break;
            }
            let mut segment = event.segment;
            for n in onset.max(start)..(onset + length).min(end) {
                let time = Time::from_samples(n, rate);
                while time >= self.segments[segment].span.1 {
                    let Some(next) = self.segments[segment].next else {
                        break;
                    };
                    segment = next;
                }
                let part = &self.segments[segment];
                if time >= part.span.1 {
                    break;
                }
                let age = (n - onset) as f64 / rate as f64;
                let mut gain = part.gain(time);
                if part.next.is_none() {
                    gain *= ((part.span.1 - time).as_seconds() / 0.001).clamp(0.0, 1.0) as f32;
                }
                let value = waveform(age, event.button) * gain;
                let offset = (n - start) as usize * 2;
                out[offset] += value;
                out[offset + 1] += value;
            }
        }
    }
}

fn waveform(age: f64, button: MouseButton) -> f32 {
    let x = age / LENGTH.as_seconds();
    if !(0.0..1.0).contains(&x) {
        return 0.0;
    }
    let frequency = match button {
        MouseButton::Right => 1200.0,
        MouseButton::Middle => 1500.0,
        MouseButton::Left => 1800.0,
    };
    let phase = std::f64::consts::TAU * frequency * age;
    let envelope = (std::f64::consts::PI * x).sin().powi(2) * (-6.0 * x).exp();
    (0.7 * envelope * (phase.sin() + 0.35 * (phase * 1.83).sin())) as f32
}

fn collect(
    project: &Project,
    timeline: &Timeline,
    parents: &[Clock],
    route: &[TrackId],
    outer: (Time, Time),
    out: &mut Vec<Segment>,
) {
    for track in timeline.tracks.iter().filter(|track| !track.muted) {
        let mut route = route.to_vec();
        route.push(track.id);
        for clip in track.clips.iter().filter(|clip| !clip.is_still()) {
            let Some(start) = root_time(clip.start, parents) else {
                continue;
            };
            let Some(end) = root_time(clip.end(), parents) else {
                continue;
            };
            let span = (start.max(outer.0), end.min(outer.1));
            if span.0 >= span.1 {
                continue;
            }
            let mut clocks = parents.to_vec();
            clocks.push(Clock {
                start: clip.start,
                duration: clip.duration,
                source_in: clip.source_in,
                speed: clip.speed,
                audio: clip.audio.clone(),
                volume: track.volume,
            });
            match &clip.source {
                ClipSource::Group(group) => {
                    collect(project, &group.timeline, &clocks, &route, span, out)
                }
                ClipSource::Media {
                    video_stream: Some(stream),
                    ..
                } => {
                    if let Some(sound) = clip.cursor.click_sound
                        && let Some(path) = project.cursor_path(clip)
                    {
                        out.push(Segment {
                            path: path.to_path_buf(),
                            stream: *stream,
                            route: route.clone(),
                            clocks,
                            span,
                            volume: sound.volume.clamp(0.0, 2.0),
                            next: None,
                        });
                    }
                }
                _ => {}
            }
        }
    }
}

pub(crate) fn has_click_audio(clip: &Clip) -> bool {
    match &clip.source {
        ClipSource::Group(group) => group
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(has_click_audio),
        ClipSource::Media {
            video_stream: Some(_),
            ..
        } => clip.cursor.click_sound.is_some(),
        _ => false,
    }
}
