use super::*;

pub fn update(app: &mut EditorApp, ctx: &Context) {
    composition::update(app, ctx);
    let current = identity::current(app);
    let review = &mut app.silence_review;
    if review
        .job
        .as_ref()
        .is_some_and(|job| Some(&job.stamp) != current.as_ref())
    {
        review.invalidate(Phase::Stale);
    }
    if review.phase != Phase::Pending {
        return;
    }
    let Some(job) = &review.job else {
        return;
    };
    let Some(worker) = &review.worker else {
        return;
    };
    match worker.status(&job.ticket) {
        Status::Pending => ctx.request_repaint_after(Duration::from_millis(50)),
        Status::Ready(report) => {
            review.ranges = report
                .candidates
                .iter()
                .filter_map(|candidate| mapping::timeline_range(&job.clip, &candidate.cut))
                .collect();
            review.quantized = report.timing.precision == AudioTimingPrecision::QuantizedConsistent;
            review.phase = Phase::Ready;
            review.reveal_result = None;
            review.scroll_to_results = true;
        }
        Status::Failed(error) => review.failed(&error),
        Status::Cancelled => review.invalidate(Phase::Cancelled),
        Status::Stale => review.invalidate(Phase::Stale),
    }
}

pub fn start(app: &mut EditorApp, ctx: &Context) {
    update(app, ctx);
    if app.silence_review.composition.is_busy() {
        return;
    }
    let Some(stamp) = identity::current(app) else {
        return;
    };
    let Some(clip) = stamp.clip(app) else {
        return;
    };
    let review = &mut app.silence_review;
    if review.phase == Phase::Pending {
        return;
    }
    // An explicitly retried failed thread can be replaced only after it has
    // finished; ordinary source failures keep and reuse the same worker.
    if review.worker.as_ref().is_some_and(Worker::is_finished) {
        review.worker = None;
    }
    if review.worker.is_none() {
        match Worker::spawn(review.repaint.clone()) {
            Ok(worker) => review.worker = Some(worker),
            Err(error) => {
                review.failed(&error);
                return;
            }
        }
    }
    match review.worker.as_ref().unwrap().request(stamp.request()) {
        Ok(ticket) => {
            review.composition.invalidate(Phase::Idle);
            review.job = Some(Job {
                stamp,
                clip,
                ticket,
            });
            review.ranges.clear();
            review.marked.reset();
            review.quantized = false;
            review.scroll_to_results = false;
            review.reveal_result = None;
            review.phase = Phase::Pending;
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        Err(error) => review.failed(&error),
    }
}

pub fn cancel(app: &mut EditorApp) {
    app.silence_review.invalidate(Phase::Cancelled);
}

pub fn select(app: &mut EditorApp, index: usize) {
    let current = identity::current(app);
    let review = &mut app.silence_review;
    if review.phase != Phase::Ready
        || review
            .job
            .as_ref()
            .is_none_or(|job| Some(&job.stamp) != current.as_ref())
    {
        review.invalidate(Phase::Stale);
        return;
    }
    let Some(range) = review.ranges.get(index).cloned() else {
        return;
    };
    review.reveal_result = Some(index);
    app.preview = None;
    app.player.pause();
    app.state.preview_time = None;
    app.state.timeline.range = Some((range.start, range.end));
    app.state.playhead = range.start;
    app.state.timeline.scroll_seconds = (range.start.as_seconds() - 0.5).max(0.0) as f32;
}
