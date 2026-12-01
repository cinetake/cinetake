//! Chapters share the model's source-clock resolver with timeline display/snapping.

use ct_media::Chapter;
use ct_model::{Project, Time};

pub(super) fn collect(project: &Project, range: (Time, Time)) -> Vec<Chapter> {
    collect_chapters(project, range, |number| format!("Chapter {number}"))
}

/// Collects canonical chapters relative to a nonnegative half-open export range.
/// The fallback receives a one-based chapter number only when all coalesced
/// labels at that point are empty. Invalid or empty ranges yield no chapters.
/// Metadata admission and output escaping are responsibilities of the caller.
pub fn collect_chapters(
    project: &Project,
    range: (Time, Time),
    mut fallback: impl FnMut(usize) -> String,
) -> Vec<Chapter> {
    let (start, end) = range;
    if start < Time::ZERO || end <= start {
        return Vec::new();
    }
    let mut points: Vec<(Time, Vec<String>)> = Vec::new();
    for marker in project.timeline.resolved_markers() {
        if marker.time < start || marker.time >= end {
            continue;
        }
        if let Some((time, labels)) = points.last_mut()
            && *time == marker.time
        {
            if !marker.label.is_empty() && !labels.contains(&marker.label) {
                labels.push(marker.label);
            }
        } else {
            let labels = if marker.label.is_empty() {
                Vec::new()
            } else {
                vec![marker.label]
            };
            points.push((marker.time, labels));
        }
    }
    points
        .iter()
        .enumerate()
        .map(|(index, (time, labels))| Chapter {
            start: *time - start,
            end: points.get(index + 1).map_or(end, |point| point.0) - start,
            title: if labels.is_empty() {
                fallback(index + 1)
            } else {
                labels.join(" · ")
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Clip, ClipSource, Group, Speed, Timeline};

    fn s(t: f64) -> Time {
        Time::from_seconds(t)
    }

    #[test]
    fn nested_clip_points_rebase_coalesce_and_never_produce_empty_chapters() {
        let mut child = Timeline::with_tracks(1);
        let id = child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    s(6.0),
                    ClipSource::Color([0; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        child.add_clip_marker(id, s(2.0), "Clip α").unwrap();
        child.add_marker(s(2.0), "Timeline Б");
        child.add_marker(s(4.0), "");
        let mut wrapper = Clip::new(
            s(1.0),
            s(3.0),
            ClipSource::Group(Box::new(Group::new(child))),
            Time::ZERO,
            Some(s(6.0)),
        );
        wrapper.speed = Speed::from_factor(2.0);
        let mut project = Project::default();
        project.timeline.insert_clip(0, wrapper).unwrap();
        project.timeline.add_marker(s(2.0), "Clip α");
        project.timeline.add_marker(s(3.5), "Excluded");
        let chapters = collect(&project, (s(1.5), s(3.5)));
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].start, s(0.5));
        assert_eq!(chapters[0].end, s(1.5));
        assert_eq!(chapters[0].title, "Clip α · Timeline Б");
        assert_eq!(chapters[1].title, "Chapter 2");
        assert_eq!(chapters[1].end, s(2.0));
        assert!(chapters.iter().all(|chapter| chapter.start < chapter.end));
    }
}

#[cfg(test)]
mod canonical_tests;
