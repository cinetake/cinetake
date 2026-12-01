//! Palette entry points share the visible setup, cancellation and review transaction.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    Cancel,
    Apply,
    SaveSource,
    OpenStored,
    VerifySource,
    CancelVerify,
    SeekSegment,
    SeekWord,
    ReviewCut,
    CorrectText,
    DiscardCorrection,
    RangeStart,
    RangeEnd,
    PreviewRange,
    AuditionRange,
    StopAudition,
    ClearPreview,
    RemoveSaved,
    ConfirmRemove,
    CancelRemove,
    PreviousSegment,
    NextSegment,
    PrepareStoredCaptions,
}

impl Command {
    pub const ALL: [Self; 24] = [
        Self::Open,
        Self::Cancel,
        Self::Apply,
        Self::SaveSource,
        Self::OpenStored,
        Self::VerifySource,
        Self::CancelVerify,
        Self::SeekSegment,
        Self::SeekWord,
        Self::ReviewCut,
        Self::CorrectText,
        Self::DiscardCorrection,
        Self::RangeStart,
        Self::RangeEnd,
        Self::PreviewRange,
        Self::AuditionRange,
        Self::StopAudition,
        Self::ClearPreview,
        Self::RemoveSaved,
        Self::ConfirmRemove,
        Self::CancelRemove,
        Self::PreviousSegment,
        Self::NextSegment,
        Self::PrepareStoredCaptions,
    ];

    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Open => "caption.generate",
            Self::Cancel => "caption.generate.cancel",
            Self::Apply => "caption.generate.apply",
            Self::SaveSource => "transcript.save-reviewed",
            Self::OpenStored => "transcript.open",
            Self::VerifySource => "transcript.verify-source",
            Self::CancelVerify => "transcript.cancel-verification",
            Self::SeekSegment => "transcript.seek-segment",
            Self::SeekWord => "transcript.seek-word",
            Self::ReviewCut => "transcript.review-cut",
            Self::CorrectText => "transcript.correct-text",
            Self::DiscardCorrection => "transcript.discard-correction",
            Self::RangeStart => "transcript.range-start",
            Self::RangeEnd => "transcript.range-end",
            Self::PreviewRange => "transcript.preview-range",
            Self::AuditionRange => "transcript.audition-range",
            Self::StopAudition => "transcript.stop-audition",
            Self::ClearPreview => "transcript.clear-preview",
            Self::RemoveSaved => "transcript.remove-saved",
            Self::ConfirmRemove => "transcript.confirm-removal",
            Self::CancelRemove => "transcript.cancel-removal",
            Self::PreviousSegment => "transcript.previous-segment",
            Self::NextSegment => "transcript.next-segment",
            Self::PrepareStoredCaptions => "transcript.prepare-captions",
        }
    }

    pub fn label(self) -> String {
        ct_i18n::tr(match self {
            Self::Open => "cap-generate",
            Self::Cancel => "cap-generate-cancel",
            Self::Apply => "cap-generate-apply",
            Self::SaveSource => "transcript-save",
            Self::OpenStored => "transcript-open",
            Self::VerifySource => "transcript-verify",
            Self::CancelVerify => "transcript-cancel-verify",
            Self::SeekSegment => "transcript-seek",
            Self::SeekWord => "transcript-seek-word",
            Self::ReviewCut => "transcript-cut-title",
            Self::CorrectText => "transcript-correct",
            Self::DiscardCorrection => "transcript-discard-correction",
            Self::RangeStart => "transcript-span-start",
            Self::RangeEnd => "transcript-span-end",
            Self::PreviewRange => "transcript-span-preview",
            Self::AuditionRange => "transcript-span-audition",
            Self::StopAudition => "transcript-span-stop",
            Self::ClearPreview => "transcript-span-clear",
            Self::RemoveSaved => "transcript-remove",
            Self::ConfirmRemove => "transcript-remove-confirm",
            Self::CancelRemove => "transcript-remove-cancel",
            Self::PreviousSegment => "transcript-previous-segment",
            Self::NextSegment => "transcript-next-segment",
            Self::PrepareStoredCaptions => "transcript-caption-prepare",
        })
    }

    pub fn enabled(self, app: &EditorApp) -> bool {
        match self {
            // Opening setup does not require a configured runtime or begin inference.
            Self::Open => true,
            Self::Cancel => {
                app.transcription_review.active.is_some() || app.transcription_review.is_busy()
            }
            Self::Apply => can_apply(app),
            Self::SaveSource => transcripts::can_save(app),
            Self::OpenStored => true,
            Self::VerifySource => transcripts::can_verify(app),
            Self::CancelVerify => app.transcription_review.transcripts.is_verifying(),
            Self::SeekSegment => transcripts::can_seek(app),
            Self::SeekWord => transcripts::word_navigation::can_seek_selected(app),
            Self::ReviewCut => transcripts::reviewed_cut::can_open(app),
            Self::CorrectText => transcripts::can_correct(app),
            Self::DiscardCorrection => transcripts::can_discard_correction(app),
            Self::RangeStart => transcripts::span_review::can_mark_start(app),
            Self::RangeEnd => transcripts::span_review::can_mark_end(app),
            Self::PreviewRange => transcripts::span_review::can_preview(app),
            Self::AuditionRange => transcripts::span_review::can_audition(app),
            Self::StopAudition => transcripts::span_review::can_stop(app),
            Self::ClearPreview => transcripts::span_review::can_clear_preview(app),
            Self::RemoveSaved => transcripts::removal::can_propose(app),
            Self::ConfirmRemove => transcripts::removal::can_confirm(app),
            Self::CancelRemove => transcripts::removal::pending(app).is_some(),
            Self::PreviousSegment => transcripts::segment_navigation::target(app, false).is_some(),
            Self::NextSegment => transcripts::segment_navigation::target(app, true).is_some(),
            Self::PrepareStoredCaptions => transcripts::caption_append::can_prepare(app),
        }
    }

    pub fn execute(self, app: &mut EditorApp, ctx: &Context) {
        if !self.enabled(app) {
            return;
        }
        match self {
            Self::Open => open(app),
            Self::Cancel => cancel(app),
            Self::SaveSource => {
                transcripts::save_reviewed(app, ctx);
            }
            Self::OpenStored => transcripts::open(app),
            Self::VerifySource => {
                transcripts::verify(app, ctx);
            }
            Self::CancelVerify => transcripts::cancel_verification(app),
            Self::SeekSegment => {
                transcripts::seek(app);
            }
            Self::SeekWord => {
                transcripts::word_navigation::seek_selected(app);
            }
            Self::ReviewCut => {
                transcripts::reviewed_cut::open(app);
            }
            Self::CorrectText => {
                transcripts::correct(app);
            }
            Self::DiscardCorrection => {
                transcripts::request_discard_correction(app);
            }
            Self::PrepareStoredCaptions => {
                transcripts::caption_append::prepare(app, ctx);
            }
            Self::RangeStart => {
                transcripts::span_review::mark_start(app);
            }
            Self::RangeEnd => {
                transcripts::span_review::mark_end(app);
            }
            Self::PreviewRange => {
                transcripts::span_review::preview(app);
            }
            Self::AuditionRange => {
                transcripts::span_review::audition(app, ctx);
            }
            Self::StopAudition => transcripts::span_review::stop(app),
            Self::ClearPreview => transcripts::span_review::clear_preview(app),
            Self::RemoveSaved => {
                transcripts::removal::propose(app);
            }
            Self::ConfirmRemove => {
                transcripts::removal::confirm(app);
            }
            Self::CancelRemove => transcripts::removal::cancel(app),
            Self::PreviousSegment | Self::NextSegment => {
                transcripts::segment_navigation::step(app, self == Self::NextSegment);
            }
            Self::Apply => {
                // Apply owns its pre/post finish_live_edit freshness checks.
                apply(app, ctx);
            }
        }
    }
}
