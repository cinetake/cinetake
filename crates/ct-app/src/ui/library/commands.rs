//! Searchable library operations. Saving retains the existing explicit name field.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryCommand {
    SaveComposition,
    SaveEffects,
    SaveTemplate,
    Insert,
    ApplyEffects,
    NewFromTemplate,
    Rename,
    Remove,
    Refresh,
    Cancel,
}

impl LibraryCommand {
    pub fn label(self) -> String {
        tr(match self {
            Self::SaveComposition => "library-save-selection",
            Self::SaveEffects => "library-save-effects",
            Self::SaveTemplate => "library-save-template",
            Self::Insert => "library-insert",
            Self::ApplyEffects => "library-apply",
            Self::NewFromTemplate => "library-new-from-template",
            Self::Rename => "library-rename",
            Self::Remove => "library-remove",
            Self::Refresh => "library-refresh",
            Self::Cancel => "library-cancel",
        })
    }

    pub fn enabled(self, app: &EditorApp) -> bool {
        let state = &app.state.library;
        if state.root.is_none() {
            return false;
        }
        if matches!(self, Self::Insert | Self::ApplyEffects) && app.is_focused_scope_locked() {
            return false;
        }
        let entry = selected(app);
        let ready = !state.is_saving();
        match self {
            Self::SaveComposition => ready && !app.state.selection.is_empty(),
            Self::SaveEffects => ready && app.state.selection.len() == 1,
            Self::SaveTemplate => ready,
            Self::Insert => entry.is_some_and(|entry| entry.kind == AssetKind::Composition),
            Self::ApplyEffects => {
                editable_effect_targets(app, &app.state.selection)
                    && entry.is_some_and(|entry| entry.kind == AssetKind::Effects)
            }
            Self::NewFromTemplate => {
                ready && entry.is_some_and(|entry| entry.kind == AssetKind::Template)
            }
            Self::Rename | Self::Remove => ready && entry.is_some(),
            Self::Refresh => true,
            Self::Cancel => !ready,
        }
    }

    pub fn execute(self, app: &mut EditorApp, ctx: &egui::Context) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        app.state.active_tool = crate::ui::tools::Tool::Library;
        app.settings.show_tools = true;
        match self {
            Self::SaveComposition => save(app, ctx, AssetKind::Composition),
            Self::SaveEffects => save(app, ctx, AssetKind::Effects),
            Self::SaveTemplate => save(app, ctx, AssetKind::Template),
            Self::Insert | Self::ApplyEffects | Self::NewFromTemplate => {
                if let Some(entry) = selected(app).cloned() {
                    apply_entry(app, &entry, None, None);
                }
            }
            Self::Refresh => app.state.library.refresh(),
            Self::Cancel => {
                if let Some(job) = &app.state.library.job {
                    job.cancel.store(true, Ordering::Release);
                }
            }
            Self::Rename => {
                request_name(ctx);
                if app.state.library.name.trim().is_empty() {
                    request_name(ctx);
                    return;
                }
                if let Some(entry) = selected(app).cloned() {
                    if entry.name == app.state.library.name {
                        return;
                    }
                    let library = AssetLibrary::new(app.state.library.root.clone().unwrap());
                    match library.rename(&entry.id, &app.state.library.name) {
                        Ok(()) => app.state.library.refresh(),
                        Err(error) => report(app, error),
                    }
                }
            }
            Self::Remove => {
                if let Some(entry) = selected(app).cloned() {
                    let library = AssetLibrary::new(app.state.library.root.clone().unwrap());
                    match library.archive(&entry.id) {
                        Ok(()) => {
                            app.state.library.selected = None;
                            app.state.library.refresh();
                        }
                        Err(error) => report(app, error),
                    }
                }
            }
        }
    }
}

pub(super) fn editable_effect_targets(app: &EditorApp, ids: &[ClipId]) -> bool {
    !app.is_focused_scope_locked()
        && !ids.is_empty()
        && ids.iter().all(|id| {
            app.project()
                .timeline
                .find(*id)
                .is_some_and(|at| !app.project().timeline.tracks[at.track].locked)
        })
}

fn selected(app: &EditorApp) -> Option<&AssetEntry> {
    app.state
        .library
        .scan
        .as_ref()?
        .entries
        .iter()
        .find(|entry| Some(&entry.id) == app.state.library.selected.as_ref())
}
