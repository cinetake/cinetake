//! The export chapters as plain text lines ("0:00 Title") for video descriptions.

use crate::app::EditorApp;
use ct_i18n::tr;
use ct_media::Chapter;
use ct_model::{Project, Time};

/// Chapters as text, and whether they meet what video platforms commonly require
/// before they show chapters: at least three, each at least ten seconds long.
#[derive(Debug, Clone, PartialEq)]
pub struct ChapterList {
    pub text: String,
    pub meets_platform_minimums: bool,
}

/// One line per export chapter of the whole project. Lists start at 0:00, so a
/// first marker after the start gets an `intro` chapter before it. `None` without
/// markers inside the timeline.
pub fn chapter_list(
    project: &Project,
    fallback: impl FnMut(usize) -> String,
    intro: &str,
) -> Option<ChapterList> {
    let end = project.timeline.end();
    let mut chapters = ct_engine::export::collect_chapters(project, (Time::ZERO, end), fallback);
    let first = chapters.first()?.start;
    if first > Time::ZERO {
        chapters.insert(
            0,
            Chapter {
                start: Time::ZERO,
                end: first,
                title: intro.to_owned(),
            },
        );
    }
    let minimum = Time::from_seconds(10.0);
    let meets_platform_minimums = chapters.len() >= 3
        && chapters
            .iter()
            .all(|chapter| chapter.end - chapter.start >= minimum);
    let text = chapters
        .iter()
        .map(|chapter| {
            let title = chapter
                .title
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            format!("{} {title}", stamp(chapter.start))
        })
        .collect::<Vec<_>>()
        .join("\n");
    Some(ChapterList {
        text,
        meets_platform_minimums,
    })
}

/// Whole seconds as `M:SS`, or `H:MM:SS` from one hour on.
fn stamp(time: Time) -> String {
    let seconds = time.as_millis().max(0) / 1000;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Whether the whole project has a marker inside its timeline, without building
/// the list (menus and the open markers window ask every frame).
pub fn available(app: &EditorApp) -> bool {
    let timeline = &app.root_project().timeline;
    let end = timeline.end();
    timeline
        .resolved_marker_refs()
        .iter()
        .any(|marker| marker.time >= Time::ZERO && marker.time < end)
}

/// The chapter list of the open document's whole project, in the UI language.
pub fn list(app: &EditorApp) -> Option<ChapterList> {
    chapter_list(
        app.root_project(),
        |number| ct_i18n::tr!("html-player-chapter", number = number as i64),
        &tr("marker-chapters-intro"),
    )
}

/// Copies the chapter list and says whether platforms would show it.
pub fn copy(app: &mut EditorApp) {
    let Some(list) = list(app) else {
        return;
    };
    app.state.clipboard_text = Some(list.text);
    let message = if list.meets_platform_minimums {
        "marker-chapters-copied"
    } else {
        "marker-chapters-short"
    };
    app.notify(tr(message), false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Clip, ClipSource};

    fn project(seconds: f64, markers: &[(f64, &str)]) -> Project {
        let mut project = Project::default();
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(seconds),
                    ClipSource::Color([1, 2, 3, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        for (time, label) in markers {
            project
                .timeline
                .add_marker(Time::from_seconds(*time), *label);
        }
        project
    }

    fn chapters_of(project: &Project) -> Option<ChapterList> {
        chapter_list(project, |number| format!("Chapter {number}"), "Intro")
    }

    #[test]
    fn lists_start_at_zero_with_one_line_per_chapter() {
        let p = project(
            4000.0,
            &[(15.0, "Setup"), (75.5, ""), (3725.0, "Two\nlines  here")],
        );
        let list = chapters_of(&p).unwrap();
        assert_eq!(
            list.text,
            "0:00 Intro\n0:15 Setup\n1:15 Chapter 2\n1:02:05 Two lines here"
        );
        assert!(list.meets_platform_minimums);
    }

    #[test]
    fn a_marker_at_zero_needs_no_intro_and_short_chapters_are_reported() {
        let p = project(30.0, &[(0.0, "Start"), (5.0, "Soon"), (20.0, "End")]);
        let list = chapters_of(&p).unwrap();
        assert_eq!(list.text, "0:00 Start\n0:05 Soon\n0:20 End");
        assert!(
            !list.meets_platform_minimums,
            "the first chapter is 5 s long"
        );
        let two = project(60.0, &[(20.0, "Only")]);
        assert!(
            !chapters_of(&two).unwrap().meets_platform_minimums,
            "two chapters"
        );
    }

    #[test]
    fn markers_outside_the_timeline_give_no_list() {
        assert_eq!(chapters_of(&project(10.0, &[(12.0, "After")])), None);
        assert_eq!(chapters_of(&project(10.0, &[])), None);
    }
}
