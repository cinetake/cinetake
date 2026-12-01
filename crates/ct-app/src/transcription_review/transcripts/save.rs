//! Saving source data is distinct from applying selected timeline caption rows.
use super::*;
use ct_model::ClipSource;

pub(in crate::transcription_review) struct Confirmation {
    pub existing: SourceTranscript,
    serial: u64,
    texts: Vec<String>,
}
fn texts(app: &EditorApp) -> Vec<String> {
    app.transcription_review
        .draft
        .as_ref()
        .map(|draft| draft.rows.iter().map(|row| row.cue.text.clone()).collect())
        .unwrap_or_default()
}
pub fn can_save(app: &EditorApp) -> bool {
    let review = &app.transcription_review;
    review.phase == Phase::Ready
        && !review.is_busy()
        && authority::idle(app)
        && review
            .active
            .as_ref()
            .is_some_and(|active| active.stamp.current(app))
        && review.draft.as_ref().is_some_and(|draft| {
            draft
                .accepted
                .analysis
                .as_ref()
                .is_some_and(|analysis| analysis.segments.len() == draft.rows.len())
        })
}
fn source(app: &EditorApp) -> Option<(ct_model::MediaId, usize)> {
    match app.transcription_review.active.as_ref()?.stamp.clip.source {
        ClipSource::Media {
            media,
            audio_stream: Some(stream),
            ..
        } => Some((media, stream)),
        _ => None,
    }
}
/// First click proposes replacement; it never authorizes replacement implicitly.
pub fn save_reviewed(app: &mut EditorApp, ctx: &Context) -> bool {
    super::super::update(app, ctx);
    if !can_save(app) {
        return false;
    }
    let Some((media, stream)) = source(app) else {
        return false;
    };
    if let Some(existing) = app
        .root_project()
        .transcripts
        .for_source(media, stream)
        .cloned()
    {
        app.transcription_review.replace_transcript = Some(Confirmation {
            existing,
            serial: app.transcription_review.serial,
            texts: texts(app),
        });
        return false;
    }
    commit(app, ctx, false)
}
pub fn confirm_save(app: &mut EditorApp, ctx: &Context) -> bool {
    commit(app, ctx, true)
}
fn confirmed(app: &EditorApp) -> bool {
    let Some(confirm) = &app.transcription_review.replace_transcript else {
        return false;
    };
    confirm.serial == app.transcription_review.serial
        && confirm.texts == texts(app)
        && app.root_project().transcripts.get(&confirm.existing.id) == Some(&confirm.existing)
}
fn commit(app: &mut EditorApp, ctx: &Context, replace: bool) -> bool {
    super::super::update(app, ctx);
    if !can_save(app) || (replace && !confirmed(app)) {
        return false;
    }
    if !app
        .transcription_review
        .active
        .as_ref()
        .unwrap()
        .stamp
        .files_current()
    {
        app.transcription_review.invalidate(Phase::Stale);
        return false;
    }
    app.finish_live_edit();
    super::super::update(app, ctx);
    if !can_save(app) || (replace && !confirmed(app)) {
        return false;
    }
    let review = &app.transcription_review;
    let active = review.active.as_ref().unwrap();
    let draft = review.draft.as_ref().unwrap();
    if !active.stamp.files_current() || !draft.accepted.source.matches(&active.stamp.media.path) {
        app.transcription_review.invalidate(Phase::Stale);
        return false;
    }
    let (media, stream) = source(app).unwrap();
    let Some(stream) = active
        .stamp
        .media
        .info
        .audio
        .iter()
        .find(|s| s.index == stream)
        .cloned()
    else {
        return false;
    };
    let mut analysis = draft.accepted.analysis.clone().unwrap();
    // Production's native admission creates one cue per raw segment, in order.
    // Caption inclusion flags never filter this independent source record.
    for (segment, row) in analysis.segments.iter_mut().zip(&draft.rows) {
        segment.reviewed_text = row.cue.text.clone();
    }
    let crop = active.stamp.request().crop;
    if analysis.timing.requested_start != crop.start
        || analysis.timing.requested_end != crop.end
        || analysis.validate().is_err()
    {
        app.transcription_review.error = Some("transcript-refused".into());
        return false;
    }
    let expected = app.root_project().transcripts.clone();
    let item = active.stamp.media.clone();
    let saved = app.edit_root(&ct_i18n::tr("transcript-save"), move |project| {
        if project.transcripts != expected || project.media(media) != Some(&item) {
            return Err(EditError::Nothing);
        }
        let word_count = analysis
            .word_points
            .as_ref()
            .map_or(0, |points| points.anchors.len());
        let (id, segment_ids, word_ids) =
            ids::allocate(analysis.segments.len(), word_count).map_err(|_| EditError::Nothing)?;
        let record =
            SourceTranscript::new_with_word_ids(id, media, stream, analysis, segment_ids, word_ids)
                .map_err(|_| EditError::Nothing)?;
        project
            .transcripts
            .upsert(record, replace)
            .map_err(|_| EditError::Nothing)?;
        Ok(id)
    });
    if let Some(id) = saved {
        app.transcription_review.invalidate(Phase::SavedTranscript);
        app.transcription_review.error = None;
        open(app);
        select_record(app, id);
        true
    } else {
        app.transcription_review.error = Some("transcript-refused".into());
        false
    }
}
