//! Controlled evaluations run inside the real coordinator loop, without devices.

use super::*;
use std::collections::{HashMap, VecDeque};
use std::sync::{Condvar, Mutex};
use std::thread::{self, JoinHandle, ThreadId};
use std::time::{Duration, Instant};

mod controlled;
use controlled::Controlled;

const DEADLINE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Complete,
    Error,
    Panic,
}

#[derive(Clone, Debug)]
pub enum Event {
    Created(u32, ThreadId),
    Configured(u32, AnalysisConfig),
    Source(u32, AnalysisSource),
    Snapshot(u32, usize),
    Entered(u32, usize, usize),
    Checked(u32, bool),
    Dropping(u32, ThreadId),
    Dropped(u32),
}

#[derive(Default)]
pub struct Gate {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Gate {
    pub fn release(&self) {
        *self.open.lock().unwrap_or_else(|p| p.into_inner()) = true;
        self.changed.notify_all();
    }

    fn wait(&self) -> bool {
        let open = self.open.lock().unwrap_or_else(|p| p.into_inner());
        let (open, _) = self
            .changed
            .wait_timeout_while(open, DEADLINE, |open| !*open)
            .unwrap_or_else(|p| p.into_inner());
        *open
    }
}

pub struct Action {
    pub gate: Option<Arc<Gate>>,
    pub outcome: Outcome,
}

impl Action {
    pub fn held(gate: &Arc<Gate>, outcome: Outcome) -> Self {
        Self {
            gate: Some(gate.clone()),
            outcome,
        }
    }

    pub fn immediate(outcome: Outcome) -> Self {
        Self {
            gate: None,
            outcome,
        }
    }
}

pub struct Plan {
    pub actions: VecDeque<Action>,
    pub drop_gate: Option<Arc<Gate>>,
}

impl Plan {
    pub fn new(actions: impl IntoIterator<Item = Action>) -> Self {
        Self {
            actions: actions.into_iter().collect(),
            drop_gate: None,
        }
    }
}

#[derive(Default)]
struct State {
    events: Vec<Event>,
    timed_out: bool,
    active: usize,
    maximum_active: usize,
}

#[derive(Default)]
pub struct Observer {
    state: Mutex<State>,
    changed: Condvar,
}

impl Observer {
    fn event(&self, event: Event) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        match event {
            Event::Created(..) => {
                state.active += 1;
                state.maximum_active = state.maximum_active.max(state.active);
            }
            Event::Dropped(_) => state.active -= 1,
            _ => {}
        }
        state.events.push(event);
        self.changed.notify_all();
    }

    fn timeout(&self) {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .timed_out = true;
        self.changed.notify_all();
    }

    pub fn until(&self, predicate: impl Fn(&[Event]) -> bool) -> bool {
        let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let (state, _) = self
            .changed
            .wait_timeout_while(state, DEADLINE, |state| !predicate(&state.events))
            .unwrap_or_else(|p| p.into_inner());
        predicate(&state.events)
    }

    pub fn no_extra_creation_for(&self, duration: Duration, count: usize) -> bool {
        let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let (state, _) = self
            .changed
            .wait_timeout_while(state, duration, |state| {
                state
                    .events
                    .iter()
                    .filter(|e| matches!(e, Event::Created(..)))
                    .count()
                    == count
            })
            .unwrap_or_else(|p| p.into_inner());
        state
            .events
            .iter()
            .filter(|e| matches!(e, Event::Created(..)))
            .count()
            == count
    }

    pub fn lookup_until(
        &self,
        worker: &LevelWorker,
        at: Time,
        predicate: impl Fn(&Lookup) -> bool,
    ) -> Lookup {
        self.value_until(|| worker.lookup(at), predicate)
    }

    pub fn window_until(
        &self,
        worker: &LevelWorker,
        at: Time,
        predicate: impl Fn(&EnvelopeLookup) -> bool,
    ) -> EnvelopeLookup {
        self.value_until(|| worker.lookup_window(at), predicate)
    }

    pub fn spectrum_until(
        &self,
        worker: &LevelWorker,
        at: Time,
        predicate: impl Fn(&SpectrumLookup) -> bool,
    ) -> SpectrumLookup {
        self.value_until(|| worker.lookup_spectrum(at), predicate)
    }

    pub fn completed_until(&self, worker: &LevelWorker, wanted: usize) -> usize {
        self.value_until(|| worker.completed_buckets(), |count| *count == wanted)
    }

    fn value_until<T>(&self, read: impl Fn() -> T, predicate: impl Fn(&T) -> bool) -> T {
        let deadline = Instant::now() + DEADLINE;
        loop {
            let value = read();
            if predicate(&value) || Instant::now() >= deadline {
                return value;
            }
            // Publication may notify between lookup and this wait. The bounded
            // recheck avoids making the fixture depend on the same wake protocol.
            let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            drop(
                self.changed
                    .wait_timeout(state, Duration::from_millis(5))
                    .unwrap_or_else(|p| p.into_inner()),
            );
        }
    }
}

pub struct Harness {
    pub owner: Option<LevelWorker>,
    pub observer: Arc<Observer>,
    gates: Vec<Arc<Gate>>,
    rescue: Arc<Shared>,
    exited: mpsc::Receiver<bool>,
    thread: Option<JoinHandle<()>>,
    cleaned: bool,
}

struct Exited(mpsc::Sender<bool>);

impl Drop for Exited {
    fn drop(&mut self) {
        let _ = self.0.send(thread::panicking());
    }
}

impl Harness {
    pub fn new(
        id: u32,
        plans: impl IntoIterator<Item = (u32, Plan)>,
        gates: Vec<Arc<Gate>>,
    ) -> Self {
        Self::with_config(
            id,
            AnalysisConfig {
                mode: PayloadMode::Peaks,
                max_buckets: 512,
            },
            plans,
            gates,
        )
    }

    pub fn with_config(
        id: u32,
        config: AnalysisConfig,
        plans: impl IntoIterator<Item = (u32, Plan)>,
        gates: Vec<Arc<Gate>>,
    ) -> Self {
        Self::build_source(
            project(id),
            AnalysisSource::Composition,
            config,
            plans,
            gates,
            |project, _| project.settings.canvas[0],
        )
    }

    pub fn with_source(
        project: Arc<Project>,
        source: AnalysisSource,
        config: AnalysisConfig,
        plans: impl IntoIterator<Item = (u32, Plan)>,
        gates: Vec<Arc<Gate>>,
    ) -> Self {
        Self::build_source(
            project,
            source,
            config,
            plans,
            gates,
            |project, source| match source {
                AnalysisSource::Composition => 1,
                AnalysisSource::RootTrackPreMaster(track) => {
                    project.timeline.track_index(track).unwrap() as u32 + 2
                }
            },
        )
    }

    fn build_source(
        project: Arc<Project>,
        source: AnalysisSource,
        config: AnalysisConfig,
        plans: impl IntoIterator<Item = (u32, Plan)>,
        gates: Vec<Arc<Gate>>,
        identify: fn(&Project, AnalysisSource) -> u32,
    ) -> Self {
        let observer = Arc::new(Observer::default());
        let seen = observer.clone();
        let repaint = observer.clone();
        let mut plans: HashMap<_, _> = plans.into_iter().collect();
        let (exited_tx, exited) = mpsc::channel();
        let owner = LevelWorker::start_with_source_using(
            project,
            source,
            config,
            Arc::new(move || repaint.changed.notify_all()),
            move |project, source, config| {
                let id = identify(&project, source);
                seen.event(Event::Created(id, thread::current().id()));
                seen.event(Event::Configured(id, config));
                seen.event(Event::Source(id, source));
                seen.event(Event::Snapshot(id, Arc::as_ptr(&project) as usize));
                let plan = plans.remove(&id).unwrap_or_else(|| Plan::new([]));
                Ok(Box::new(Controlled::new(id, plan, seen.clone())) as Box<dyn Evaluation>)
            },
            move |work| {
                thread::Builder::new().spawn(move || {
                    let _exit = Exited(exited_tx);
                    work();
                })
            },
        )
        .unwrap();
        let rescue = owner.shared.clone();
        Self {
            owner: Some(owner),
            observer,
            gates,
            rescue,
            exited,
            thread: None,
            cleaned: false,
        }
    }

    pub fn worker(&self) -> &LevelWorker {
        self.owner.as_ref().unwrap()
    }

    pub fn release_and_stop(&self) {
        self.rescue.stop();
        for gate in &self.gates {
            gate.release();
        }
    }

    pub fn join_stopped_while_owner_lives(&mut self) -> bool {
        self.release_and_stop();
        self.owner
            .as_mut()
            .and_then(|owner| owner.thread.take())
            .is_some_and(|thread| thread.join().is_ok())
    }

    pub fn finish(mut self) -> (Vec<Event>, bool, usize) {
        self.cleanup();
        let state = self
            .observer
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        (state.events.clone(), state.timed_out, state.maximum_active)
    }

    fn cleanup(&mut self) {
        if self.cleaned {
            return;
        }
        self.cleaned = true;
        // Release before joining even after a test or worker panic.
        let mut owner = self.owner.take();
        self.release_and_stop();
        if let Some(owner) = &mut owner {
            self.thread = owner.thread.take();
        }
        drop(owner);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            self.observer.timeout();
        }
        // In the owner-Drop control the real handle stayed in that owner. Observe
        // return of the actual worker function without claiming an OS-thread join.
        if self.exited.recv_timeout(DEADLINE) != Ok(false) {
            self.observer.timeout();
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.cleanup();
    }
}

pub fn project(id: u32) -> Arc<Project> {
    let mut project = Project::default();
    project.settings.canvas[0] = id;
    Arc::new(project)
}

pub fn time(count: usize) -> Time {
    Time::from_samples((count * BUCKET_FRAMES) as i64, SAMPLE_RATE)
}

pub fn peak(id: u32, count: usize) -> StereoPeak {
    if count == 0 {
        StereoPeak::default()
    } else {
        StereoPeak([id as f32 / 16.0, count as f32 / 1024.0])
    }
}

pub fn envelope(id: u32, count: usize) -> StereoEnvelope {
    let peak = peak(id, count).0;
    StereoEnvelope {
        min: [-peak[0], -peak[1]],
        max: [peak[0] / 2.0, peak[1] / 2.0],
    }
}

pub fn window(id: u32, count: usize) -> EnvelopeWindow {
    let mut result = [StereoEnvelope::default(); WINDOW_BUCKETS];
    let start = count.saturating_sub(WINDOW_BUCKETS);
    let retained = count - start;
    for (slot, complete) in result[WINDOW_BUCKETS - retained..]
        .iter_mut()
        .zip(start + 1..=count)
    {
        *slot = envelope(id, complete);
    }
    result
}

pub fn bands(id: u32, count: usize) -> SpectrumBands {
    if count < FIRST_SPECTRUM_BUCKET {
        return SpectrumBands::default();
    }
    SpectrumBands(std::array::from_fn(|channel| {
        std::array::from_fn(|bin| {
            (id * 1000 + count as u32 + channel as u32 * 100 + bin as u32) as u16
        })
    }))
}

pub fn spectrum(id: u32, count: usize) -> SpectrumSnapshot {
    SpectrumSnapshot {
        window: window(id, count),
        bands: (count >= FIRST_SPECTRUM_BUCKET).then(|| bands(id, count)),
    }
}
