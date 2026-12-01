use super::*;

type Decoder = Option<(Source, Option<ct_media::ThumbnailDecoder>)>;

pub(super) fn run(
    jobs: Receiver<Job>,
    results: Sender<Completed>,
    ctx: Context,
    stop: Arc<AtomicBool>,
) {
    let mut decoder: Decoder = None;
    for job in &jobs {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let completed = decode(&job, &mut decoder, &stop);
        // Reuse only within a queued batch. An idle worker must not pin a source
        // file, and the final completion is published only after closing it.
        if jobs.is_empty() {
            decoder = None;
        }
        // Only a published result needs a frame: cancelled work changes nothing on
        // screen, and a frame for it would only keep an idle UI repainting.
        if let Some(completed) = completed {
            if results.send(completed).is_err() {
                break;
            }
            ctx.request_repaint();
        }
        // The outstanding-work guard also covers cancelled jobs and repaint
        // publication, even after the UI clears all pending tile requests.
        drop(job);
    }
}

fn decode(job: &Job, decoder: &mut Decoder, stop: &AtomicBool) -> Option<Completed> {
    if !job.wanted.load(Ordering::Relaxed) {
        return None;
    }
    if decoder
        .as_ref()
        .is_none_or(|(source, _)| source != &job.key.source)
    {
        let opened = ct_media::ThumbnailDecoder::open(
            &job.key.source.path,
            job.key.source.stream,
            job.key.source.rotation,
            MAXIMUM_SIZE,
        )
        .ok();
        // Consecutive queued tiles of a missing source reuse the failed open.
        *decoder = Some((job.key.source.clone(), opened));
    }
    if !job.wanted.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
        return None;
    }
    let frame = decoder
        .as_mut()
        .and_then(|(_, decoder)| decoder.as_mut())
        .and_then(|decoder| decoder.frame_at(job.key.at).ok());
    if !job.wanted.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
        return None;
    }
    Some(Completed {
        key: job.key.clone(),
        ticket: job.ticket,
        frame,
    })
}
