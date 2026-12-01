//! Places live drawings inside a source-sized composition, so later layout,
//! crop, speed and cuts keep them aligned with the recorded screen.
use ct_engine::composition::fitted_size;
use ct_model::recording_drawing::RecordingDrawings;
use ct_model::{
    Animatable, Clip, ClipId, ClipSource, EditError, EditResult, Group, Project, Time, Timeline,
};

pub fn attach(
    project: &mut Project,
    screen: ClipId,
    log: &RecordingDrawings,
    track_name: &str,
) -> EditResult<()> {
    if log.items.is_empty() {
        return Ok(());
    }
    let original = project
        .timeline
        .clip(screen)
        .ok_or(EditError::NotFound)?
        .clone();
    let ClipSource::Media {
        media,
        video_stream: Some(stream),
        ..
    } = original.source
    else {
        return Ok(());
    };
    let item = project.media(media).ok_or(EditError::NotFound)?;
    let Some(video) = item.info.video_stream(stream) else {
        return Ok(());
    };
    // A log for another capture geometry must never mask the wrong region.
    if log.size != video.display_size() {
        return Err(EditError::UnsupportedGroup(
            "drawing log does not match the recording dimensions".into(),
        ));
    }
    let name = item.name.clone();
    let duration = original.source_len.unwrap_or(original.duration);
    let mut timeline = Timeline::default();
    timeline.tracks.clear();
    timeline.add_track(0);
    let mut picture = original.clone();
    picture.id = ClipId(0);
    picture.start = Time::ZERO;
    picture.source_in = Time::ZERO;
    picture.duration = duration;
    picture.speed = ct_model::Speed::NORMAL;
    picture.transform = Default::default();
    picture.effects = Default::default();
    picture.audio = Default::default();
    picture.transitions = Default::default();
    picture.link = None;
    picture.sync_group = None;
    picture.edit_link = None;
    picture.markers.clear();
    timeline.insert_clip(0, picture)?;
    let mut count = 0;
    for item in &log.items {
        let start = item.start.max(Time::ZERO);
        let end = item.end.unwrap_or(duration).min(duration);
        if end - start < ct_model::timeline::MIN_CLIP_DURATION || !item.drawing.valid(log.size) {
            continue;
        }
        let (annotation, center, rotation) = item.drawing.annotation();
        let fitted = fitted_size(annotation.size.map(|x| x.round().max(1.0) as u32), log.size);
        let scale = annotation.size[0] / fitted[0];
        let mut clip = Clip::new(
            start,
            end - start,
            ClipSource::Annotation(Box::new(annotation)),
            Time::ZERO,
            None,
        );
        clip.transform.position = Animatable::constant([
            center[0] - log.size[0] as f32 * 0.5,
            center[1] - log.size[1] as f32 * 0.5,
        ]);
        clip.transform.rotation = Animatable::constant(rotation);
        clip.transform.scale = Animatable::constant(scale);
        // One lane per object preserves creation order even when lifetimes overlap.
        let track = timeline.tracks.len();
        timeline.add_track(track);
        timeline.tracks[track].name = Some(track_name.into());
        timeline.insert_clip(track, clip)?;
        count += 1;
    }
    if count == 0 {
        return Ok(());
    }
    timeline.validate().map_err(EditError::UnsupportedGroup)?;
    let location = project.timeline.find(screen).ok_or(EditError::NotFound)?;
    let outer = &mut project.timeline.tracks[location.track].clips[location.index];
    outer.source = ClipSource::Group(Box::new(Group {
        timeline,
        canvas: Some(log.size),
    }));
    outer.cursor = Default::default();
    outer.name = outer.name.take().or(Some(format!("{name} · {track_name}")));
    Ok(())
}
