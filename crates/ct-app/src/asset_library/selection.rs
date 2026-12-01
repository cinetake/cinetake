//! Capture reusable selections and insert independent, remapped instances.

use std::collections::HashMap;

use ct_model::matte::MatteSource;
use ct_model::{Clip, ClipId, ClipSource, EditError, Group, Project, Time, Transform};

use super::{AssetKind, LibraryError, Result};

pub fn capture(project: &Project, ids: &[ClipId], kind: AssetKind) -> Result<Project> {
    let mut asset = project.clone();
    // Source transcripts are private project metadata, not reusable asset content.
    asset.transcripts = Default::default();
    if kind == AssetKind::Template {
        return Ok(asset);
    }
    asset.settings.watermark = None;
    // Quiz questions and hotspots belong to the source project's timeline; inserting
    // or applying a composition or effects asset never reads them, and keeping them
    // would leak answer keys and raise the asset's file version.
    asset.training = Default::default();
    match kind {
        AssetKind::Template => unreachable!("templates return the complete project above"),
        AssetKind::Composition => {
            // A reusable composition owns its camera and layer spaces. Unlike a
            // group wrapper, extraction can preserve mixed following/fixed tracks.
            let extracted = asset
                .timeline
                .extract_composition(ids)
                .map_err(|_| LibraryError::InvalidSelection)?;
            asset.timeline = extracted.timeline;
        }
        AssetKind::Effects => {
            let [id] = ids else {
                return Err(LibraryError::InvalidSelection);
            };
            let source = project
                .timeline
                .clip(*id)
                .ok_or(LibraryError::InvalidSelection)?;
            if source
                .effects
                .matte
                .is_some_and(|matte| matches!(matte.source, MatteSource::Track(_)))
            {
                return Err(LibraryError::InvalidSelection);
            }
            let mut clip = source.clone();
            clip.source = ClipSource::Color([255; 4]);
            clip.start = Time::ZERO;
            clip.source_in = Time::ZERO;
            clip.source_len = None;
            clip.speed = Default::default();
            clip.link = None;
            clip.sync_group = None;
            clip.transform = Transform {
                behaviors: source.transform.behaviors.clone(),
                ..Default::default()
            };
            asset.timeline = ct_model::Timeline::with_tracks(1);
            asset
                .timeline
                .insert_clip(0, clip)
                .map_err(|_| LibraryError::InvalidSelection)?;
        }
    }
    let used: Vec<_> = asset
        .media
        .iter()
        .filter(|item| asset.is_media_used(item.id))
        .map(|item| item.id)
        .collect();
    asset.media.retain(|item| used.contains(&item.id));
    Ok(asset)
}

/// Media IDs belong to the receiving project; all references inside nested groups
/// and media mattes must move together. File contents are never modified.
fn import_media(project: &mut Project, asset: &Project) -> ct_model::Timeline {
    let mut timeline = asset.timeline.clone();
    let mut ids = HashMap::new();
    for item in &asset.media {
        let mut imported = item.clone();
        imported.id = project.new_media_id();
        ids.insert(item.id, imported.id);
        project.media.push(imported);
    }
    timeline.for_each_clip_mut(|clip| clip.remap_media_references(&ids));
    timeline.remap_ids();
    timeline
}

pub fn insert(
    project: &mut Project,
    asset: &Project,
    name: &str,
    track: usize,
    at: Time,
) -> std::result::Result<ClipId, EditError> {
    // The receiving editor applies this function transactionally. Keep the standalone
    // API atomic as well so a failed overlap cannot leave imported unused media.
    let mut next = project.clone();
    let timeline = import_media(&mut next, asset);
    let length = timeline.end();
    if length <= Time::ZERO {
        return Err(EditError::Nothing);
    }
    let mut clip = Clip::new(
        at,
        length,
        ClipSource::Group(Box::new(Group {
            timeline,
            canvas: (asset.settings.canvas != project.settings.canvas)
                .then_some(asset.settings.canvas),
        })),
        Time::ZERO,
        Some(length),
    );
    clip.name = Some(name.into());
    let id = next.timeline.insert_clip(track, clip)?;
    *project = next;
    Ok(id)
}

pub fn apply_effects(
    project: &mut Project,
    asset: &Project,
    ids: &[ClipId],
) -> std::result::Result<(), EditError> {
    if ids.is_empty() {
        return Err(EditError::Nothing);
    }
    let mut next = project.clone();
    for id in ids {
        let place = next.timeline.find(*id).ok_or(EditError::NotFound)?;
        if next.timeline.tracks[place.track].locked {
            return Err(EditError::Locked);
        }
    }
    let timeline = import_media(&mut next, asset);
    let source = timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .next()
        .ok_or(EditError::Nothing)?;
    if source
        .effects
        .matte
        .is_some_and(|matte| matches!(matte.source, MatteSource::Track(_)))
    {
        return Err(EditError::Nothing);
    }
    for id in ids {
        let place = next.timeline.find(*id).ok_or(EditError::NotFound)?;
        let clip = &mut next.timeline.tracks[place.track].clips[place.index];
        if source.effects.freeze.is_some()
            && !matches!(
                clip.source,
                ClipSource::Media {
                    video_stream: Some(_),
                    ..
                }
            )
        {
            return Err(EditError::Nothing);
        }
        clip.effects = source.effects.clone();
        clip.audio = source.audio.clone();
        clip.cursor = source.cursor.clone();
        clip.transitions = source.transitions;
        clip.transform.behaviors = source.transform.behaviors.clone();
    }
    *project = next;
    Ok(())
}

#[cfg(test)]
#[path = "selection/id_tests.rs"]
pub(crate) mod id_tests;
