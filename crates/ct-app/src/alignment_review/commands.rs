use crate::EditorApp;
use egui::Context;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    Analyze,
    Cancel,
    Original,
    Aligned,
    Stop,
    Apply,
}
impl Command {
    pub const ALL: [Self; 7] = [
        Self::Open,
        Self::Analyze,
        Self::Cancel,
        Self::Original,
        Self::Aligned,
        Self::Stop,
        Self::Apply,
    ];
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Open => "audio.align",
            Self::Analyze => "audio.align.analyze",
            Self::Cancel => "audio.align.cancel",
            Self::Original => "audio.align.original",
            Self::Aligned => "audio.align.aligned",
            Self::Stop => "audio.align.stop",
            Self::Apply => "audio.align.apply",
        }
    }
    pub fn label(self) -> String {
        ct_i18n::tr(match self {
            Self::Open => "align-audio",
            Self::Analyze => "align-audio-analyze",
            Self::Cancel => "align-audio-cancel",
            Self::Original => "align-audio-original",
            Self::Aligned => "align-audio-aligned",
            Self::Stop => "align-audio-stop",
            Self::Apply => "align-audio-apply",
        })
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        match self {
            Self::Open => true,
            Self::Analyze => super::can_start(app),
            Self::Cancel => app.alignment_review.active.is_some() || app.alignment_review.is_busy(),
            Self::Original | Self::Aligned => super::can_apply(app) && super::audition_allowed(app),
            Self::Stop => {
                app.alignment_review.output.is_some() || app.alignment_review.render.is_some()
            }
            Self::Apply => super::can_apply(app),
        }
    }
    pub fn execute(self, app: &mut EditorApp, ctx: &Context) {
        if !self.enabled(app) {
            return;
        }
        match self {
            Self::Open => super::open(app),
            Self::Analyze => {
                super::start(app, ctx);
            }
            Self::Cancel => super::cancel(app),
            Self::Original => {
                super::audition(app, ctx, super::audition::Mode::Original);
            }
            Self::Aligned => {
                super::audition(app, ctx, super::audition::Mode::Aligned);
            }
            Self::Stop => app.alignment_review.stop_audio(),
            Self::Apply => {
                super::apply(app, ctx);
            }
        }
    }
}
