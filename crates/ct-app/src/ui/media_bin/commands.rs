//! Explicit media targets keep tile menus and palette dispatch consistent.
use crate::{
    app::EditorApp,
    media_browser::{Filter, Sort},
    media_library::EntryStatus,
};
use ct_i18n::tr;
use ct_model::MediaId;
use egui::Context;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Preview,
    AddToTimeline,
    Remove,
    Replace,
    Relink,
    GenerateProxy,
    GenerateProxy360,
    GenerateProxy1080,
    GenerateProxyBatch,
    CancelProxyBatch,
    UseProxy,
    UseOriginal,
    CancelProxy,
    RemoveProxy,
    Filter(Filter),
    Sort(Sort),
    ReverseSort,
}

/// Replacement also accepts selected timeline media, preserving the existing
/// palette shortcut. An explicit stale bin selection never targets another clip.
pub fn selected_media(app: &EditorApp) -> Option<MediaId> {
    if let Some(id) = app.state.selected_media {
        return app.root_project().media(id).map(|_| id);
    }
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    app.project()
        .timeline
        .clip(*id)?
        .source
        .media_id()
        .filter(|id| app.root_project().media(*id).is_some())
}

/// Shared by the missing-file rows, which already know the item and its status.
pub(super) fn can_edit_media(app: &EditorApp) -> bool {
    !app.state.media_replace.is_open() && !app.state.project_package.is_busy()
}

impl Command {
    pub const ALL: [Self; 25] = [
        Self::Preview,
        Self::AddToTimeline,
        Self::Remove,
        Self::Replace,
        Self::Relink,
        Self::GenerateProxy,
        Self::GenerateProxy360,
        Self::GenerateProxy1080,
        Self::GenerateProxyBatch,
        Self::CancelProxyBatch,
        Self::UseProxy,
        Self::UseOriginal,
        Self::CancelProxy,
        Self::RemoveProxy,
        Self::Filter(Filter::All),
        Self::Filter(Filter::Video),
        Self::Filter(Filter::Audio),
        Self::Filter(Filter::Images),
        Self::Filter(Filter::Used),
        Self::Filter(Filter::Unused),
        Self::Sort(Sort::Imported),
        Self::Sort(Sort::Name),
        Self::Sort(Sort::Duration),
        Self::Sort(Sort::Kind),
        Self::ReverseSort,
    ];

    pub fn label(self) -> String {
        tr(match self {
            Self::Preview => "media-preview",
            Self::AddToTimeline => "media-add-to-timeline",
            Self::Remove => "media-remove",
            Self::Replace => "palette-replace-media",
            Self::Relink => "replace-relink",
            Self::GenerateProxy => "proxy-generate",
            Self::GenerateProxy360 => "proxy-generate-360",
            Self::GenerateProxy1080 => "proxy-generate-1080",
            Self::GenerateProxyBatch => "proxy-batch-open",
            Self::CancelProxyBatch => "proxy-batch-cancel",
            Self::UseProxy => "proxy-use",
            Self::UseOriginal => "proxy-original",
            Self::CancelProxy => "proxy-cancel",
            Self::RemoveProxy => "proxy-remove",
            Self::Filter(filter) => filter.label(),
            Self::Sort(sort) => sort.label(),
            Self::ReverseSort => "media-reverse",
        })
    }

    pub fn stable_id(self) -> String {
        match self {
            Self::Preview => "media.preview",
            Self::AddToTimeline => "media.insert",
            Self::Remove => "media.remove",
            Self::Replace => "media.replace",
            Self::Relink => "media.relink",
            Self::GenerateProxy => "media.proxy.generate",
            Self::GenerateProxy360 => "media.proxy.generate-360",
            Self::GenerateProxy1080 => "media.proxy.generate-1080",
            Self::GenerateProxyBatch => "media.proxy.batch",
            Self::CancelProxyBatch => "media.proxy.batch-cancel",
            Self::UseProxy => "media.proxy.use",
            Self::UseOriginal => "media.proxy.original",
            Self::CancelProxy => "media.proxy.cancel",
            Self::RemoveProxy => "media.proxy.remove",
            Self::Filter(Filter::All) => "media.filter.all",
            Self::Filter(Filter::Video) => "media.filter.video",
            Self::Filter(Filter::Audio) => "media.filter.audio",
            Self::Filter(Filter::Images) => "media.filter.images",
            Self::Filter(Filter::Used) => "media.filter.used",
            Self::Filter(Filter::Unused) => "media.filter.unused",
            Self::Sort(Sort::Imported) => "media.sort.imported",
            Self::Sort(Sort::Name) => "media.sort.name",
            Self::Sort(Sort::Duration) => "media.sort.duration",
            Self::Sort(Sort::Kind) => "media.sort.kind",
            Self::ReverseSort => "media.sort.reverse",
        }
        .into()
    }

    pub fn target(self, app: &EditorApp) -> Option<MediaId> {
        match self {
            Self::Replace | Self::Relink => selected_media(app),
            Self::Preview
            | Self::AddToTimeline
            | Self::Remove
            | Self::GenerateProxy
            | Self::GenerateProxy360
            | Self::GenerateProxy1080
            | Self::UseProxy
            | Self::UseOriginal
            | Self::CancelProxy
            | Self::RemoveProxy => app.state.selected_media,
            _ => None,
        }
    }

    pub fn enabled(self, app: &EditorApp) -> bool {
        match self {
            Self::GenerateProxyBatch => crate::ui::proxy_batch::can_open(app),
            Self::CancelProxyBatch => app.proxies.batch_active(),
            Self::Filter(_) | Self::Sort(_) | Self::ReverseSort => true,
            _ => self.target(app).is_some_and(|id| self.enabled_for(app, id)),
        }
    }

    pub fn enabled_for(self, app: &EditorApp, id: MediaId) -> bool {
        if !can_edit_media(app) {
            return false;
        }
        let item = app.root_project().media(id);
        let entry = app.media.get(id);
        let ready = item.zip(entry).is_some_and(|(item, entry)| {
            item.path.is_file()
                && entry.status == EntryStatus::Ready
                && entry.path == item.path
                && entry.info.as_ref() == Some(&item.info)
        });
        match self {
            Self::Preview => ready,
            Self::AddToTimeline => ready && !app.is_focused_scope_locked(),
            Self::Remove => {
                !app.root_project().is_media_used(id)
                    && (item.is_some()
                        || entry
                            .is_some_and(|entry| matches!(entry.status, EntryStatus::Failed(_))))
            }
            Self::Replace => item.is_some(),
            Self::Relink => item.is_some_and(|item| !item.path.is_file()),
            Self::GenerateProxy | Self::GenerateProxy360 | Self::GenerateProxy1080 => {
                ready
                    && item.is_some_and(|item| item.info.kind() == Some(ct_model::MediaKind::Video))
                    && app.media.proxy_cache().proxy_epoch().is_some()
                    && !app.proxies.explicit_busy()
            }
            Self::UseProxy => {
                ready && app.proxies.ready_streams(id) > 0 && !app.proxies.enabled(id)
            }
            Self::UseOriginal => app.proxies.enabled(id),
            Self::CancelProxy => {
                !app.proxies.batch_active()
                    && matches!(
                        app.proxies.status(id),
                        crate::proxies::Status::Running { .. }
                    )
            }
            Self::RemoveProxy => app.proxies.ready_streams(id) > 0 && !app.proxies.explicit_busy(),
            _ => false,
        }
    }

    pub fn execute(self, app: &mut EditorApp, ctx: &Context) {
        if !self.enabled(app) {
            return;
        }
        match self {
            Self::GenerateProxyBatch => {
                crate::ui::proxy_batch::open(app);
                return;
            }
            Self::CancelProxyBatch => {
                app.proxies.cancel();
                ctx.request_repaint();
                return;
            }
            Self::Filter(filter) => app.state.media_browser.filter = filter,
            Self::Sort(sort) => app.state.media_browser.sort = sort,
            Self::ReverseSort => app.state.media_browser.reverse = !app.state.media_browser.reverse,
            _ => {
                if let Some(id) = self.target(app) {
                    self.execute_for(app, ctx, id);
                }
                return;
            }
        }
        app.state.active_tool = crate::ui::tools::Tool::Media;
        app.settings.show_tools = true;
    }

    pub fn execute_for(self, app: &mut EditorApp, ctx: &Context, id: MediaId) {
        if !self.enabled_for(app, id) {
            return;
        }
        app.finish_live_edit();
        match self {
            Self::Preview => {
                app.state.selected_media = Some(id);
                app.open_preview(ctx, id);
            }
            Self::AddToTimeline => {
                app.add_media_to_timeline(id, app.state.focused_track, app.state.playhead);
            }
            Self::Remove => app.remove_media(id),
            Self::Replace | Self::Relink => crate::media_replace::request(ctx, app, id),
            Self::GenerateProxy
            | Self::GenerateProxy360
            | Self::GenerateProxy1080
            | Self::RemoveProxy => {
                if let Some(request) = app.media.proxy_request(app.doc.instance_id(), id) {
                    let cache = app.media.proxy_cache();
                    let repaint = ctx.clone();
                    let repaint = std::sync::Arc::new(move || repaint.request_repaint());
                    let result = if self != Self::RemoveProxy {
                        let profile = match self {
                            Self::GenerateProxy360 => crate::proxies::Profile::P360,
                            Self::GenerateProxy1080 => crate::proxies::Profile::P1080,
                            _ => crate::proxies::Profile::P720,
                        };
                        app.proxies
                            .start_with_profile(cache, request, profile, repaint)
                    } else {
                        app.proxies.remove(cache, request, repaint)
                    };
                    if let Err(error) = result {
                        app.notify(super::proxy::failure_message(&error), true);
                    }
                }
            }
            Self::UseProxy | Self::UseOriginal => {
                app.proxies.set_enabled(id, self == Self::UseProxy);
            }
            Self::CancelProxy => app.proxies.cancel(),
            _ => {}
        }
        app.sync_preview_proxies(ctx);
    }
}
