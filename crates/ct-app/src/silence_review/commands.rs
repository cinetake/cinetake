use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Analyze,
    Cancel,
    Retry,
    Previous,
    Next,
    Apply,
    Mark,
    Remove,
    ClearMarked,
    ApplyMarked,
    CompositionAnalyze,
    CompositionCancel,
    CompositionPrevious,
    CompositionNext,
    CompositionApply,
    CompositionClose,
    CompositionMark,
    CompositionRemove,
    CompositionClearMarked,
    CompositionApplyMarked,
}
impl Command {
    pub const ALL: [Self; 20] = [
        Self::Analyze,
        Self::Cancel,
        Self::Retry,
        Self::Previous,
        Self::Next,
        Self::Apply,
        Self::Mark,
        Self::Remove,
        Self::ClearMarked,
        Self::ApplyMarked,
        Self::CompositionAnalyze,
        Self::CompositionCancel,
        Self::CompositionPrevious,
        Self::CompositionNext,
        Self::CompositionApply,
        Self::CompositionClose,
        Self::CompositionMark,
        Self::CompositionRemove,
        Self::CompositionClearMarked,
        Self::CompositionApplyMarked,
    ];
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Analyze => "silence.analyze",
            Self::Cancel => "silence.cancel",
            Self::Retry => "silence.retry",
            Self::Previous => "silence.previous",
            Self::Next => "silence.next",
            Self::Apply => "silence.apply",
            Self::Mark => "silence.mark",
            Self::Remove => "silence.unmark",
            Self::ClearMarked => "silence.clear-marked",
            Self::ApplyMarked => "silence.apply-marked",
            Self::CompositionAnalyze => "silence.composition.analyze",
            Self::CompositionCancel => "silence.composition.cancel",
            Self::CompositionPrevious => "silence.composition.previous",
            Self::CompositionNext => "silence.composition.next",
            Self::CompositionApply => "silence.composition.apply",
            Self::CompositionClose => "silence.composition.close",
            Self::CompositionMark => "silence.composition.mark",
            Self::CompositionRemove => "silence.composition.unmark",
            Self::CompositionClearMarked => "silence.composition.clear-marked",
            Self::CompositionApplyMarked => "silence.composition.apply-marked",
        }
    }
    pub fn label(self) -> String {
        ct_i18n::tr(match self {
            Self::Analyze => "silence-analyze",
            Self::Cancel => "silence-cancel",
            Self::Retry => "silence-retry",
            Self::Previous => "silence-previous",
            Self::Next => "silence-next",
            Self::Apply => "silence-cut-apply",
            Self::Mark => "silence-batch-mark-command",
            Self::Remove => "silence-batch-remove",
            Self::ClearMarked => "silence-batch-clear",
            Self::ApplyMarked => "silence-batch-apply",
            Self::CompositionAnalyze => "composition-silence-analyze",
            Self::CompositionCancel => "composition-silence-cancel",
            Self::CompositionPrevious => "composition-silence-previous",
            Self::CompositionNext => "composition-silence-next",
            Self::CompositionApply => "composition-silence-apply",
            Self::CompositionClose => "composition-silence-close",
            Self::CompositionMark => "composition-silence-batch-include",
            Self::CompositionRemove => "composition-silence-batch-remove",
            Self::CompositionClearMarked => "composition-silence-batch-clear",
            Self::CompositionApplyMarked => "composition-silence-batch-apply",
        })
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        let phase = app.silence_review.phase();
        match self {
            Self::CompositionMark => composition::batch::can_mark(app).is_ok(),
            Self::CompositionRemove => composition::batch::current_index(app).is_ok_and(|index| {
                composition::batch::marked_ranges(app).any(|(candidate, _)| candidate == index)
            }),
            Self::CompositionClearMarked => composition::batch::marked_count(app) > 0,
            Self::CompositionApplyMarked => composition::batch::can_apply(app).is_ok(),
            Self::CompositionAnalyze => composition::can_start(app),
            Self::CompositionCancel => app.silence_review.composition.phase() == Phase::Pending,
            Self::CompositionPrevious => composition::target(app, false).is_some(),
            Self::CompositionNext => composition::target(app, true).is_some(),
            Self::CompositionApply => composition::current_cut(app).is_ok(),
            Self::CompositionClose => {
                app.silence_review.composition.expanded
                    || app.silence_review.composition.has_authority()
            }
            Self::Mark => batch::can_mark(app).is_ok(),
            Self::Remove => batch::current_index(app).is_ok_and(|index| {
                batch::marked_ranges(app).any(|(candidate, _)| candidate == index)
            }),
            Self::ClearMarked => batch::marked_count(app) > 0,
            Self::ApplyMarked => batch::can_apply(app).is_ok(),
            Self::Apply => current_cut(app).is_ok(),
            Self::Cancel => phase == Phase::Pending,
            Self::Previous => navigation::target(app, Direction::Previous).is_some(),
            Self::Next => navigation::target(app, Direction::Next).is_some(),
            Self::Analyze => {
                phase != Phase::Pending
                    && identity::current(app).is_some()
                    && !app.silence_review.composition.is_busy()
            }
            Self::Retry => {
                matches!(phase, Phase::Failed | Phase::Cancelled | Phase::Stale)
                    && identity::current(app).is_some()
                    && !app.silence_review.composition.is_busy()
            }
        }
    }
    pub fn execute(self, app: &mut EditorApp, ctx: &Context) {
        if self.execute_composition(app, ctx) {
            return;
        }
        if self == Self::Apply {
            // The edit boundary rechecks freshness itself. Generic update would
            // erase a retained rejected review before the user can inspect it.
            apply(app);
            return;
        }
        if self.execute_batch(app) {
            return;
        }
        update(app, ctx);
        if !self.enabled(app) {
            return;
        }
        app.state.active_tool = crate::ui::tools::Tool::AudioFx;
        app.settings.show_tools = true;
        match self {
            Self::Analyze | Self::Retry => start(app, ctx),
            Self::Cancel => cancel(app),
            Self::Previous => navigate(app, Direction::Previous),
            Self::Next => navigate(app, Direction::Next),
            Self::Apply | Self::Mark | Self::Remove | Self::ClearMarked | Self::ApplyMarked => {
                unreachable!("handled before updating the review")
            }
            Self::CompositionAnalyze
            | Self::CompositionCancel
            | Self::CompositionPrevious
            | Self::CompositionNext
            | Self::CompositionApply
            | Self::CompositionClose
            | Self::CompositionMark
            | Self::CompositionRemove
            | Self::CompositionClearMarked
            | Self::CompositionApplyMarked => unreachable!("handled composition command"),
        }
    }

    fn execute_composition(self, app: &mut EditorApp, ctx: &Context) -> bool {
        if !matches!(
            self,
            Self::CompositionAnalyze
                | Self::CompositionCancel
                | Self::CompositionPrevious
                | Self::CompositionNext
                | Self::CompositionApply
                | Self::CompositionClose
                | Self::CompositionMark
                | Self::CompositionRemove
                | Self::CompositionClearMarked
                | Self::CompositionApplyMarked
        ) {
            return false;
        }
        if !self.enabled(app) {
            return true;
        }
        app.state.active_tool = crate::ui::tools::Tool::AudioFx;
        app.settings.show_tools = true;
        match self {
            Self::CompositionAnalyze => {
                composition::start(app, ctx);
            }
            Self::CompositionCancel => {
                composition::cancel(app);
            }
            Self::CompositionPrevious | Self::CompositionNext => {
                if let Some(index) = composition::target(app, self == Self::CompositionNext) {
                    composition::select(app, index);
                    app.silence_review.composition.expanded = true;
                }
            }
            Self::CompositionApply => {
                composition::apply(app);
            }
            Self::CompositionClose => composition::close(app),
            Self::CompositionMark
            | Self::CompositionRemove
            | Self::CompositionClearMarked
            | Self::CompositionApplyMarked => {
                let result = match self {
                    Self::CompositionMark => composition::batch::mark_current(app).map(|_| ()),
                    Self::CompositionRemove => composition::batch::remove_current(app).map(|_| ()),
                    Self::CompositionClearMarked => {
                        composition::batch::clear(app);
                        Ok(())
                    }
                    Self::CompositionApplyMarked => composition::batch::apply_marked(app),
                    _ => unreachable!("composition batch command"),
                };
                if let Err(error) = result
                    && let Some(key) = error.key()
                {
                    app.notify(ct_i18n::tr(key), true);
                }
                app.silence_review.composition.expanded = true;
            }
            _ => unreachable!("filtered composition command"),
        }
        true
    }

    fn execute_batch(self, app: &mut EditorApp) -> bool {
        // These boundaries validate their accepted job before mutation. Do not
        // run update first: a rejected command must retain the reviewed batch.
        let result = match self {
            Self::Mark => batch::mark_current(app),
            Self::Remove => batch::remove_current(app).map(|_| ()),
            Self::ClearMarked => {
                batch::clear_marked(app);
                Ok(())
            }
            Self::ApplyMarked => batch::apply_marked(app),
            _ => return false,
        };
        if let Err(error) = result
            && let Some(key) = error.key()
        {
            app.notify(ct_i18n::tr(key), true);
        }
        app.state.active_tool = crate::ui::tools::Tool::AudioFx;
        app.settings.show_tools = true;
        true
    }
}
