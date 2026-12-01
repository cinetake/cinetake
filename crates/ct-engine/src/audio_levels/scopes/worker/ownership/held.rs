use super::fixture::{WAIT, count};
use super::*;

/// Releasing on unwind prevents a failed test from stranding its detached actor.
pub(super) struct Release {
    entered: Receiver<ThreadId>,
    release: Sender<()>,
}

pub(super) struct Held {
    entered: Sender<ThreadId>,
    release: Receiver<()>,
}

pub(super) fn gate() -> (Release, Held) {
    let (entered, observed) = bounded(1);
    let (release, released) = bounded(1);
    (
        Release {
            entered: observed,
            release,
        },
        Held {
            entered,
            release: released,
        },
    )
}

impl Release {
    pub fn entered(&self) -> ThreadId {
        self.entered
            .recv_timeout(WAIT)
            .expect("actor did not enter the held operation")
    }
    pub fn open(&self) {
        let _ = self.release.try_send(());
    }
}

impl Drop for Release {
    fn drop(&mut self) {
        self.open();
    }
}

impl Held {
    fn wait(self) {
        let _ = self.entered.send(std::thread::current().id());
        // The controller releases on unwind. Do not time out here: an automatic
        // release could let a wrongly joining public Drop pass its watchdog.
        let _ = self.release.recv();
    }
}

#[derive(Clone, Copy)]
pub(super) enum Outcome {
    Success,
    Error,
    Panic,
}

pub(super) struct Step {
    pub held: Option<Held>,
    pub outcome: Outcome,
}

impl Step {
    pub fn success() -> Self {
        Self {
            held: None,
            outcome: Outcome::Success,
        }
    }
    pub fn held(held: Held, outcome: Outcome) -> Self {
        Self {
            held: Some(held),
            outcome,
        }
    }
}

pub(super) struct Construction {
    pub key: SourceKey,
    pub owner: Weak<ScopeManifest>,
    pub context: Weak<Project>,
    pub thread: ThreadId,
}

impl Construction {
    pub fn send(
        sender: &Sender<Self>,
        owner: &Arc<ScopeManifest>,
        key: &SourceKey,
        context: &Arc<Project>,
    ) {
        sender
            .send(Self {
                key: key.clone(),
                owner: Arc::downgrade(owner),
                context: Arc::downgrade(context),
                thread: std::thread::current().id(),
            })
            .unwrap();
    }
}

pub(super) struct TestEval {
    // Keep the same local owner lifetime as an actual evaluator.
    _context: Arc<Project>,
    pub value: f32,
    pub completed: usize,
    pub steps: VecDeque<Step>,
    pub drop_held: Option<Held>,
    pub drops: Option<Sender<ThreadId>>,
}

impl TestEval {
    pub fn new(context: Arc<Project>, value: f32) -> Self {
        Self {
            _context: context,
            value,
            completed: 0,
            steps: VecDeque::new(),
            drop_held: None,
            drops: None,
        }
    }
}

impl Evaluation for TestEval {
    fn evaluate(
        &mut self,
        at: Time,
        _interrupted: &dyn Fn() -> bool,
    ) -> Result<StereoPeak, LevelError> {
        let step = self.steps.pop_front().unwrap_or_else(Step::success);
        if let Some(held) = step.held {
            held.wait();
        }
        match step.outcome {
            Outcome::Success => {
                self.completed = count(at);
                Ok(StereoPeak([self.value; 2]))
            }
            Outcome::Error => Err(LevelError::NonFiniteSamples),
            Outcome::Panic => panic!("intentional stale evaluator panic"),
        }
    }

    fn cached(&self, at: Time) -> Option<StereoPeak> {
        let requested = count(at);
        if requested == 0 {
            Some(StereoPeak::default())
        } else {
            (requested <= self.completed).then_some(StereoPeak([self.value; 2]))
        }
    }

    fn completed_buckets(&self) -> usize {
        self.completed
    }
}

impl Drop for TestEval {
    fn drop(&mut self) {
        if let Some(held) = self.drop_held.take() {
            held.wait();
        }
        if let Some(sender) = &self.drops {
            let _ = sender.send(std::thread::current().id());
        }
    }
}
