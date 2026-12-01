//! Caption drawing and range-clipped soft subtitle output.

use std::borrow::Cow;

use ct_media::{SubtitleCodec, SubtitleCue, SubtitleTrack};
use ct_model::{
    ClipId, EditResult, Project, Time,
    captions::{CaptionMotionPose, CaptionTrack},
};
use ct_render::{Affine2, Layer, LayerContent};

use crate::annotations::AnnotationCache;

mod markup;
mod plain;
pub use plain::{PlainCue, plain_cues};
mod notice;
pub use notice::static_output_omits_animation;
mod typewriter;

fn display_cue(cue: &ct_model::captions::Caption) -> ct_model::captions::Caption {
    let mut cue = cue.clone();
    let display = markup::display_text(&cue.text);
    cue.text = display.text;
    cue.style.text.bold |= display.bold;
    cue.style.text.italic |= display.italic;
    cue
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptionExport {
    Off,
    #[default]
    BurnIn,
    Soft,
    Ass,
}

impl CaptionExport {
    pub const ALL: [Self; 4] = [Self::Off, Self::BurnIn, Self::Soft, Self::Ass];
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "export-captions-off",
            Self::BurnIn => "export-captions-burn",
            Self::Soft => "export-captions-soft",
            Self::Ass => "export-captions-ass",
        }
    }
}

/// Active captions stack above the bottom safe margin in deterministic cue order.
pub fn layers(
    project: &Project,
    time: Time,
    pixel_scale: f32,
    cache: &mut AnnotationCache,
) -> Vec<Layer> {
    layers_scoped(project, time, pixel_scale, cache, |id| id)
}

pub(crate) fn layers_scoped(
    project: &Project,
    time: Time,
    pixel_scale: f32,
    cache: &mut AnnotationCache,
    scoped_id: impl Fn(u64) -> u64,
) -> Vec<Layer> {
    let canvas = project.settings.canvas;
    let center_x = canvas[0] as f32 / 2.0;
    let mut bottom = canvas[1] as f32;
    let mut layers = Vec::new();
    for cue in project
        .timeline
        .captions
        .cues
        .iter()
        .filter(|cue| cue.contains(time))
    {
        let cue = display_cue(cue);
        let annotation = cue.annotation(canvas);
        let id = ClipId((1 << 55) | scoped_id(cue.id.0));
        let local = || time - cue.start;
        let reveal = cue
            .typewriter
            .as_ref()
            .and_then(|effect| typewriter::reveal_end(&cue.text, effect.progress_at(local())));
        if let Some((image, margin)) =
            cache.image_with_text_reveal(id, &annotation, pixel_scale, reveal)
        {
            bottom = bottom.min(canvas[1] as f32 - cue.style.margin);
            let size = annotation.size.map(|v| v + margin * 2.0);
            // Slide horizontally within the canvas, including the raster margin.
            // The stack height and every other cue's position stay fixed.
            let x = cue.slide_in.as_ref().map_or(center_x, |slide| {
                let distance = (center_x - size[0] / 2.0).clamp(0.0, canvas[0] as f32 * 0.035);
                center_x - distance * (1.0 - slide.progress_at(local()))
            });
            // Entrance motion scales about the cue centre and moves it by caption
            // heights; at rest it is exactly the unmoved slot.
            let pose = cue
                .motion
                .as_ref()
                .map_or(CaptionMotionPose::REST, |motion| motion.pose_at(local()));
            let y = bottom - annotation.size[1] / 2.0 + pose.lift * annotation.size[1];
            let mut layer = Layer::new(
                LayerContent::PremultipliedImage(image),
                Affine2::rect([x, y], size.map(|v| v * pose.scale), 0.0),
            );
            layer.opacity = cue
                .fade
                .as_ref()
                .map_or(1.0, |fade| fade.opacity_at(local()))
                * pose.opacity;
            layers.push(layer);
            bottom -= annotation.size[1] + 8.0;
        }
    }
    layers
}

/// Soft subtitles use output-relative times and retain a cue clipped at either edge.
pub fn subtitle_track(
    project: &Project,
    range: (Time, Time),
    codec: SubtitleCodec,
) -> SubtitleTrack {
    let cues = crate::nested_captions::all(project)
        .iter()
        .filter_map(|cue| {
            let start = cue.start.max(range.0);
            let end = cue.end.min(range.1);
            (start < end).then(|| SubtitleCue {
                start: start - range.0,
                end: end - range.0,
                text: if codec == SubtitleCodec::Ass {
                    ass_text(&display_cue(cue))
                } else if codec == SubtitleCodec::MovText {
                    markup::display_text(&cue.text).text
                } else {
                    markup::srt_text(&cue.text)
                },
            })
        })
        .collect();
    let header = (codec == SubtitleCodec::Ass).then(|| ass_header(project.settings.canvas));
    SubtitleTrack {
        codec,
        header,
        cues,
    }
}

/// The SRT/WebVTT file document at root time. Grouping moves cues into nested
/// group timelines, so those are flattened with the clocks and visibility of soft
/// subtitles. Without nested cues the root lane is used as is, which keeps the
/// verbatim original document of an unchanged import.
pub fn file_track(project: &Project) -> Cow<'_, CaptionTrack> {
    if !crate::nested_captions::has_nested(&project.timeline) {
        return Cow::Borrowed(&project.timeline.captions);
    }
    let mut track = project.timeline.captions.clone();
    track.cues = crate::nested_captions::all(project);
    Cow::Owned(track)
}

/// The inverse of [`file_track`]: an imported SRT/WebVTT document at root time
/// replaces every output cue, whichever timeline is open. It becomes the root lane,
/// and the grouped cues the file would contain leave their groups, so a file
/// exported from this project and imported again keeps each cue once. Cues a file
/// omits (hidden tracks, trimmed out of their group) stay. Removing a grouped cue
/// below a locked track refuses the import with `Locked`; like other edits, run it
/// on a copy that an error discards.
pub fn replace_file_track(project: &mut Project, mut track: CaptionTrack) -> EditResult<()> {
    crate::nested_captions::remove_nested_output(&mut project.timeline)?;
    // Following the camera is a lane setting, not part of the subtitle file.
    track.camera_follow = project.timeline.captions.camera_follow;
    project.timeline.captions = track;
    Ok(())
}

fn ass_header(canvas: [u32; 2]) -> String {
    format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {}\nPlayResY: {}\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,48,&H00FFFFFF,&H00FFFFFF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,2,0,2,40,40,64,1\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        canvas[0], canvas[1]
    )
}

fn ass_text(cue: &ct_model::captions::Caption) -> String {
    let t = &cue.style.text;
    let [r, g, b, a] = t.color;
    let font = t.font.replace(['{', '}', '\\', ','], "");
    let text = cue
        .text
        .replace('\\', "\\\\")
        .replace('{', "\\{")
        .replace('}', "\\}");
    format!(
        "{{\\fn{font}\\fs{}\\c&H{b:02X}{g:02X}{r:02X}&\\alpha&H{:02X}&\\b{}\\i{}}}{text}",
        t.size,
        255 - a,
        i32::from(t.bold),
        i32::from(t.italic)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges_clip_both_ends_and_exclude_touching_cues() {
        let mut p = Project::default();
        for (start, end, text) in [
            (0, 2000, "left"),
            (2000, 5000, "right"),
            (4000, 6000, "after"),
        ] {
            p.timeline.captions.add(
                Time::from_millis(start),
                Time::from_millis(end),
                text.into(),
            );
        }
        let track = subtitle_track(
            &p,
            (Time::from_millis(1000), Time::from_millis(4000)),
            SubtitleCodec::Srt,
        );
        assert_eq!(track.cues.len(), 2);
        assert_eq!(track.cues[0].start, Time::ZERO);
        assert_eq!(track.cues[0].end, Time::from_millis(1000));
        assert_eq!(track.cues[1].end, Time::from_millis(3000));
    }
    #[test]
    fn active_caption_boundaries_use_shared_annotation_cache() {
        let mut p = Project::default();
        p.timeline.captions.add(
            Time::from_millis(1000),
            Time::from_millis(2000),
            "Grüße Привет".into(),
        );
        let mut cache = AnnotationCache::default();
        assert!(layers(&p, Time::ZERO, 1.0, &mut cache).is_empty());
        assert_eq!(
            layers(&p, Time::from_millis(1000), 1.0, &mut cache).len(),
            1
        );
        assert!(layers(&p, Time::from_millis(2000), 1.0, &mut cache).is_empty());
    }

    #[test]
    fn soft_srt_keeps_subrip_styling_but_not_webvtt_markup() {
        let mut p = Project::default();
        p.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(1000),
            "<v Ann><c.loud>Hi</c> <00:00:00.500>there &amp; <i>you</i></v>".into(),
        );
        let track = subtitle_track(
            &p,
            (Time::ZERO, Time::from_millis(1000)),
            SubtitleCodec::Srt,
        );
        assert_eq!(track.cues[0].text, "Hi there & <i>you</i>");
    }

    #[test]
    fn file_track_flattens_grouped_cues_to_root_time_and_borrows_otherwise() {
        use ct_model::{Clip, ClipSource, Group, Timeline, captions::CaptionFormat};
        let ms = Time::from_millis;
        let mut p = Project::default();
        p.timeline.captions.add(ms(100), ms(400), "root".into());
        assert!(matches!(file_track(&p), Cow::Borrowed(_)));
        let mut child = Timeline::with_tracks(1);
        child.captions.add(ms(600), ms(900), "grouped".into());
        p.timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(2000),
                    ms(500),
                    ClipSource::Group(Box::new(Group::new(child))),
                    ms(500),
                    Some(ms(1000)),
                ),
            )
            .unwrap();
        let before = p.clone();
        let track = file_track(&p);
        assert_eq!(
            track
                .cues
                .iter()
                .map(|cue| (cue.start, cue.end, cue.text.as_str()))
                .collect::<Vec<_>>(),
            [(ms(100), ms(400), "root"), (ms(2100), ms(2400), "grouped")]
        );
        let written = track.export(CaptionFormat::Srt);
        assert!(written.contains("00:00:02,100 --> 00:00:02,400\ngrouped"));
        assert_eq!(p, before, "flattening reads the project only");
    }

    #[test]
    fn replace_file_track_takes_back_exactly_the_cues_the_file_holds() {
        use ct_model::{Clip, ClipSource, EditError, Group, Timeline, captions::CaptionFormat};
        let ms = Time::from_millis;
        let group = |text: &str, start: i64| {
            let mut child = Timeline::with_tracks(1);
            child.captions.add(ms(600), ms(900), text.into());
            // Before the group clip's source in point: trimmed out of the output.
            child
                .captions
                .add(ms(0), ms(200), format!("{text} trimmed"));
            Clip::new(
                ms(start),
                ms(500),
                ClipSource::Group(Box::new(Group::new(child))),
                ms(500),
                Some(ms(1000)),
            )
        };
        let lane = |timeline: &Timeline| -> Vec<String> {
            timeline
                .captions
                .cues
                .iter()
                .map(|cue| cue.text.clone())
                .collect()
        };
        let output = |p: &Project| -> Vec<(Time, Time, String)> {
            crate::nested_captions::all(p)
                .into_iter()
                .map(|cue| (cue.start, cue.end, cue.text))
                .collect()
        };
        let mut p = Project::default();
        p.timeline.captions.add(ms(100), ms(400), "root".into());
        p.timeline.captions.camera_follow = true;
        p.timeline.insert_clip(0, group("visible", 2000)).unwrap();
        p.timeline.add_track(1);
        p.timeline.insert_clip(1, group("hidden", 3000)).unwrap();
        p.timeline.tracks[1].hidden = true;
        let file = file_track(&p).export(CaptionFormat::Srt);
        let parsed = CaptionTrack::parse(&file, CaptionFormat::Srt).unwrap();
        assert_eq!(parsed.cues.len(), 2, "{file}");

        let mut imported = p.clone();
        replace_file_track(&mut imported, parsed.clone()).unwrap();
        assert_eq!(output(&imported), output(&p), "every output cue once");
        assert!(imported.timeline.captions.camera_follow);
        assert_eq!(lane(&imported.timeline), ["root", "visible"]);
        let ClipSource::Group(visible) = &imported.timeline.tracks[0].clips[0].source else {
            unreachable!()
        };
        assert_eq!(lane(&visible.timeline), ["visible trimmed"]);
        let ClipSource::Group(hidden) = &imported.timeline.tracks[1].clips[0].source else {
            unreachable!()
        };
        assert_eq!(lane(&hidden.timeline), ["hidden trimmed", "hidden"]);
        assert_eq!(
            file_track(&imported).export(CaptionFormat::Srt),
            file,
            "export after import keeps the same document"
        );

        p.timeline.tracks[0].locked = true;
        assert!(matches!(
            replace_file_track(&mut p.clone(), parsed.clone()),
            Err(EditError::Locked)
        ));
        // A locked group without output cues does not need to change.
        imported.timeline.tracks[0].locked = true;
        let mut again = imported.clone();
        replace_file_track(&mut again, parsed).unwrap();
        assert_eq!(again, imported);
    }
}
