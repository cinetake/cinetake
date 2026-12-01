//! Media-bin presentation and reversible cleanup; source files are never removed.

use std::cmp::Ordering;
use std::path::Path;

use ct_model::{MediaId, MediaKind, Project, Time};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Video,
    Audio,
    Images,
    Used,
    Unused,
}

impl Filter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Video,
        Self::Audio,
        Self::Images,
        Self::Used,
        Self::Unused,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "media-filter-all",
            Self::Video => "media-filter-video",
            Self::Audio => "media-filter-audio",
            Self::Images => "media-filter-images",
            Self::Used => "media-filter-used",
            Self::Unused => "media-filter-unused",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Imported,
    Name,
    Duration,
    Kind,
}

impl Sort {
    pub const ALL: [Self; 4] = [Self::Imported, Self::Name, Self::Duration, Self::Kind];
    pub fn label(self) -> &'static str {
        match self {
            Self::Imported => "media-sort-imported",
            Self::Name => "media-sort-name",
            Self::Duration => "media-sort-duration",
            Self::Kind => "media-sort-kind",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub query: String,
    pub filter: Filter,
    pub sort: Sort,
    pub reverse: bool,
}

impl State {
    pub fn matches(
        &self,
        name: &str,
        path: &Path,
        kind: Option<MediaKind>,
        used: Option<bool>,
    ) -> bool {
        let query = self.query.trim().to_lowercase();
        let name_matches = query.is_empty()
            || name.to_lowercase().contains(&query)
            || path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().to_lowercase().contains(&query));
        name_matches
            && match self.filter {
                Filter::All => true,
                Filter::Video => kind == Some(MediaKind::Video),
                Filter::Audio => kind == Some(MediaKind::Audio),
                Filter::Images => kind == Some(MediaKind::Image),
                Filter::Used => used == Some(true),
                Filter::Unused => used == Some(false),
            }
    }

    pub fn compare(
        &self,
        a: (&str, Option<Time>, Option<MediaKind>),
        b: (&str, Option<Time>, Option<MediaKind>),
    ) -> Ordering {
        let kind = |kind| match kind {
            Some(MediaKind::Video) => 0,
            Some(MediaKind::Audio) => 1,
            Some(MediaKind::Image) => 2,
            None => 3,
        };
        let result = match self.sort {
            Sort::Imported => Ordering::Equal,
            Sort::Name => a.0.to_lowercase().cmp(&b.0.to_lowercase()),
            Sort::Duration => a.1.cmp(&b.1),
            Sort::Kind => kind(a.2).cmp(&kind(b.2)),
        };
        if self.reverse {
            result.reverse()
        } else {
            result
        }
    }
}

/// Membership for one bin draw, including all nested media and matte sources.
pub struct MediaUsage {
    pub owned: std::collections::HashSet<MediaId>,
    pub used: std::collections::HashSet<MediaId>,
}

impl MediaUsage {
    pub fn new(project: &Project) -> Self {
        Self {
            owned: project.media.iter().map(|m| m.id).collect(),
            used: project.used_media_ids(),
        }
    }

    pub fn has_unused(&self) -> bool {
        !self.owned.is_subset(&self.used)
    }
}

pub fn has_unused(project: &Project) -> bool {
    let used = project.used_media_ids();
    project.media.iter().any(|item| !used.contains(&item.id))
}

pub fn remove_unused_from(project: &mut Project) -> usize {
    let used = project.used_media_ids();
    let before = project.media.len();
    project.retain_media_items(|item| used.contains(&item.id));
    before - project.media.len()
}

/// Cleanup always checks the root, including when a nested group tab is open.
pub fn remove_unused(app: &mut crate::app::EditorApp) {
    app.edit_root(&ct_i18n::tr("media-remove-unused"), |p| {
        if remove_unused_from(p) == 0 {
            return Err(ct_model::EditError::Nothing);
        }
        Ok(())
    });
    if app
        .preview
        .as_ref()
        .is_some_and(|preview| app.root_project().media(preview.media).is_none())
    {
        app.close_preview();
    }
    if app
        .state
        .selected_media
        .is_some_and(|id| app.root_project().media(id).is_none())
    {
        app.state.selected_media = None;
    }
}
