//! Explicit, runtime-only selection; accepted work belongs to the proxy Manager.
use crate::proxies::{MAX_BATCH_ENTRIES, Profile, Request};
use crate::{app::EditorApp, media_cache::MediaCache, media_library::EntryStatus};
use ct_i18n::tr;
use ct_model::{MediaId, MediaItem};
use egui::{Context, Ui};

mod picker;
mod report;

#[derive(Default)]
pub struct State {
    draft: Option<Draft>,
    progress_open: bool,
    presentation_document: Option<u64>,
    names: Vec<(MediaId, String)>,
}

impl State {
    pub fn is_open(&self) -> bool {
        self.draft.is_some()
    }
}

struct Selected {
    request: Request,
    name: String,
    stale: bool,
}

struct Draft {
    document: u64,
    cache: MediaCache,
    epoch: Option<u64>,
    profile: Profile,
    selected: Vec<Selected>,
    error: Option<String>,
}

impl Draft {
    fn owns(&self, app: &EditorApp) -> bool {
        let current = app.media.proxy_cache();
        self.document == app.doc.instance_id()
            && self.cache.same_owner(&current)
            && self.epoch == current.proxy_epoch()
    }

    fn validate_selected(&mut self, app: &EditorApp) {
        for selected in &mut self.selected {
            selected.stale |=
                !selected
                    .request
                    .is_current(app.doc.instance_id(), &app.media, app.root_project())
                    || !app
                        .root_project()
                        .media(selected.request.media)
                        .is_some_and(|item| eligible(app, item));
        }
    }

    fn source_count(&self) -> usize {
        self.selected
            .iter()
            .enumerate()
            .filter(|(index, selected)| {
                !self.selected[..*index].iter().any(|previous| {
                    previous.request.path == selected.request.path
                        && previous.request.info == selected.request.info
                })
            })
            .count()
    }
}

/// Borrowed analyzed metadata only: drawing and enabling never probe the disk.
fn eligible(app: &EditorApp, item: &MediaItem) -> bool {
    item.info.kind() == Some(ct_model::MediaKind::Video)
        && app.media.get(item.id).is_some_and(|entry| {
            entry.status == EntryStatus::Ready
                && entry.path == item.path
                && entry.info.as_ref() == Some(&item.info)
        })
}

pub fn can_open(app: &EditorApp) -> bool {
    !app.state.proxy_batch.is_open()
        && !app.proxies.explicit_busy()
        && !app.state.media_replace.is_open()
        && !app.state.project_package.is_busy()
        && app
            .root_project()
            .media
            .iter()
            .any(|item| eligible(app, item))
}

pub fn open(app: &mut EditorApp) {
    if !can_open(app) {
        return;
    }
    app.finish_live_edit();
    if !can_open(app) {
        return;
    }
    let cache = app.media.proxy_cache();
    app.state.proxy_batch.progress_open = false;
    app.state.proxy_batch.draft = Some(Draft {
        document: app.doc.instance_id(),
        epoch: cache.proxy_epoch(),
        cache,
        profile: Profile::P720,
        selected: Vec::new(),
        error: None,
    });
}

/// Called before/after every frame, including hidden drawers and early returns.
pub fn sync(app: &mut EditorApp) {
    let Some(mut draft) = app.state.proxy_batch.draft.take() else {
        clear_old_presentation(app);
        return;
    };
    if draft.owns(app) {
        draft.validate_selected(app);
        app.state.proxy_batch.draft = Some(draft);
    } else {
        app.notify(tr("proxy-batch-draft-changed"), true);
    }
    clear_old_presentation(app);
}

fn clear_old_presentation(app: &mut EditorApp) {
    if app
        .state
        .proxy_batch
        .presentation_document
        .is_some_and(|document| document != app.doc.instance_id())
    {
        app.state.proxy_batch.names.clear();
        app.state.proxy_batch.progress_open = false;
        app.state.proxy_batch.presentation_document = None;
    }
}

fn can_start(app: &EditorApp, draft: &Draft) -> bool {
    draft.owns(app)
        && draft.epoch.is_some()
        && !draft.selected.is_empty()
        && draft.selected.len() <= MAX_BATCH_ENTRIES
        && !app.proxies.explicit_busy()
        && !app.state.media_replace.is_open()
        && !app.state.project_package.is_busy()
        && draft.selected.iter().all(|selected| {
            !selected.stale
                && selected.request.is_current(
                    app.doc.instance_id(),
                    &app.media,
                    app.root_project(),
                )
                && app
                    .root_project()
                    .media(selected.request.media)
                    .is_some_and(|item| eligible(app, item))
        })
}

fn start(app: &mut EditorApp, ctx: &Context, mut draft: Draft) {
    app.finish_live_edit();
    draft.validate_selected(app);
    if !can_start(app, &draft) {
        draft.error = Some(tr("proxy-batch-start-changed"));
        app.state.proxy_batch.draft = Some(draft);
        return;
    }
    // Accepted source order follows current root project order, not click order.
    draft.selected.sort_by_key(|selected| {
        app.root_project()
            .media
            .iter()
            .position(|item| item.id == selected.request.media)
    });
    let requests = draft
        .selected
        .iter()
        .map(|selected| selected.request.clone())
        .collect();
    let repaint = ctx.clone();
    match app.proxies.start_batch(
        draft.cache.clone(),
        requests,
        draft.profile,
        std::sync::Arc::new(move || repaint.request_repaint()),
    ) {
        Ok(()) => {
            app.state.proxy_batch.names = draft
                .selected
                .into_iter()
                .map(|selected| (selected.request.media, selected.name))
                .collect();
            app.state.proxy_batch.presentation_document = Some(draft.document);
            app.state.proxy_batch.progress_open = true;
            ctx.request_repaint();
        }
        Err(error) => {
            draft.error = Some(super::media_bin::proxy_failure_message(&error));
            app.state.proxy_batch.draft = Some(draft);
        }
    }
}

pub fn drawer(ui: &mut Ui, app: &mut EditorApp) {
    use super::media_bin::commands::Command;
    if ui
        .add_enabled(
            Command::GenerateProxyBatch.enabled(app),
            egui::Button::new(Command::GenerateProxyBatch.label()),
        )
        .clicked()
    {
        Command::GenerateProxyBatch.execute(app, ui.ctx());
    }
    if let Some(report) = app.proxies.batch_report() {
        ui.label(ct_i18n::tr!(
            "proxy-batch-count",
            items = report.selected_entries as i64,
            sources = report.rows.len() as i64
        ));
        if ui.button(tr("proxy-batch-show")).clicked() {
            app.state.proxy_batch.progress_open = true;
        }
        if app.proxies.batch_active()
            && !app.state.proxy_batch.progress_open
            && ui.button(Command::CancelProxyBatch.label()).clicked()
        {
            Command::CancelProxyBatch.execute(app, ui.ctx());
        }
    }
    ui.add_space(6.0);
}

pub fn show(ctx: &Context, app: &mut EditorApp) {
    // Media analysis may have delivered since the frame's initial owner check.
    sync(app);
    report::show(ctx, app);
    picker::show(ctx, app);
}
