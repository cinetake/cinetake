//! Where recorded material lands on the timeline: the webcam as a picture-in-picture
//! above the screen, each recorded sound and narration on a free track.

use ct_engine::composition::fitted_size;
use ct_model::{Animatable, Time, Track, Transform};

/// Width of the webcam picture as a share of the canvas width.
pub const PIP_WIDTH: f32 = 0.25;
/// The webcam picture never takes more than this share of the canvas height (portrait
/// cameras).
const PIP_MAX_HEIGHT: f32 = 0.4;
/// Gap between the webcam picture and the canvas edges, as a share of the canvas width.
pub const PIP_MARGIN: f32 = 0.025;

/// The transform that shows a picture of `source` size (display orientation) as a
/// picture-in-picture: about a quarter of the canvas width, in the bottom right corner
/// with a margin.
pub fn picture_in_picture(source: [u32; 2], canvas: [u32; 2]) -> Transform {
    // Scale 1 is the source fitted into the canvas (see `fitted_size`).
    let fitted = fitted_size(source, canvas);
    let (cw, ch) = (canvas[0] as f32, canvas[1] as f32);
    let scale = (cw * PIP_WIDTH / fitted[0]).min(ch * PIP_MAX_HEIGHT / fitted[1]);
    let size = [fitted[0] * scale, fitted[1] * scale];
    let margin = (cw * PIP_MARGIN).round();
    Transform {
        scale: Animatable::constant(scale),
        // Offset of the picture's centre from the canvas centre.
        position: Animatable::constant([
            cw / 2.0 - margin - size[0] / 2.0,
            ch / 2.0 - margin - size[1] / 2.0,
        ]),
        ..Transform::default()
    }
}

/// The track for a recording's webcam picture called `name` from `start` to `end`: one
/// above the screen's lowest track that is free then and shows it as placed (not locked
/// or hidden, and not magnetic, which would move it away from the screen). See
/// [`part_track`] for the order.
pub fn webcam_track(tracks: &[Track], start: Time, end: Time, name: &str) -> Option<usize> {
    part_track(tracks, start, end, name, |track| {
        !track.locked && !track.hidden && !track.magnetic
    })
}

/// The track for a recorded sound (microphone, system audio) called `name` from `start`
/// to `end`: one above the screen's lowest track that is free then, is not hidden and
/// plays it as recorded (see [`plays_voice_as_recorded`]). See [`part_track`] for the
/// order.
pub fn recorded_sound_track(tracks: &[Track], start: Time, end: Time, name: &str) -> Option<usize> {
    part_track(tracks, start, end, name, |track| {
        !track.hidden && plays_voice_as_recorded(track)
    })
}

/// The lowest track above the screen's lowest one that is free from `start` to `end` and
/// `fits`: preferably one named after the part (an earlier recording created it), then
/// an unnamed one. Tracks named otherwise (by the user, or after another part) are left
/// alone, so the parts of later recordings line up with the earlier ones.
fn part_track(
    tracks: &[Track],
    start: Time,
    end: Time,
    name: &str,
    fits: impl Fn(&Track) -> bool,
) -> Option<usize> {
    let free = |index: &usize| fits(&tracks[*index]) && tracks[*index].is_free(start, end, &[]);
    let named = |wanted: Option<&str>| {
        (1..tracks.len())
            .filter(free)
            .find(|index| tracks[*index].name.as_deref() == wanted)
    };
    named(Some(name)).or_else(|| named(None))
}

/// The track for a narration from `start` to `end`: the lowest one that is free then and
/// plays it as recorded, where it was recorded.
pub fn narration_track(tracks: &[Track], start: Time, end: Time) -> Option<usize> {
    tracks
        .iter()
        .position(|track| plays_voice_as_recorded(track) && track.is_free(start, end, &[]))
}

/// Whether recorded voice placed on `track` plays as it was recorded: the track takes
/// clips (not locked), plays them (not muted), keeps them where they are put (not
/// magnetic), at their own volume, and is not one that ducks under speech (music):
/// speech there would be lowered itself instead of lowering the music.
pub fn plays_voice_as_recorded(track: &Track) -> bool {
    !track.locked
        && !track.muted
        && !track.magnetic
        && track.ducking.is_none()
        && track.volume == 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Clip, ClipSource, Timeline};

    fn secs(s: f64) -> Time {
        Time::from_seconds(s)
    }

    /// The picture's rectangle on the canvas: left, top, right, bottom.
    fn rect(source: [u32; 2], canvas: [u32; 2]) -> [f32; 4] {
        let t = picture_in_picture(source, canvas);
        let fitted = fitted_size(source, canvas);
        let (scale, [x, y]) = (t.scale.value, t.position.value);
        let (w, h) = (fitted[0] * scale, fitted[1] * scale);
        let (cx, cy) = (canvas[0] as f32 / 2.0 + x, canvas[1] as f32 / 2.0 + y);
        [cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0]
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
    }

    #[test]
    fn the_webcam_sits_bottom_right_at_a_quarter_width() {
        // 720p camera on a 1080p canvas: 480×270, 48 px from the right and bottom.
        let r = rect([1280, 720], [1920, 1080]);
        assert!(close(r, [1392.0, 762.0, 1872.0, 1032.0]), "{r:?}");
        // A 4:3 camera keeps its shape.
        let r = rect([640, 480], [1920, 1080]);
        assert!(close(r, [1392.0, 672.0, 1872.0, 1032.0]), "{r:?}");
        // A camera larger than the canvas is shrunk the same way.
        let r = rect([3840, 2160], [1280, 720]);
        assert!(close(r, [928.0, 508.0, 1248.0, 688.0]), "{r:?}");
    }

    #[test]
    fn a_portrait_camera_is_limited_by_height() {
        // 1080×1920 on a 1080p canvas: 40 % of the height, 432 px.
        let r = rect([1080, 1920], [1920, 1080]);
        assert!((r[3] - r[1] - 432.0).abs() < 0.01, "{r:?}");
        assert!((r[2] - 1872.0).abs() < 0.01 && (r[3] - 1032.0).abs() < 0.01);
        // On a vertical canvas the width rule applies: 270 px of 1080.
        let r = rect([1280, 720], [1080, 1920]);
        assert!((r[2] - r[0] - 270.0).abs() < 0.01, "{r:?}");
    }

    fn busy(timeline: &mut Timeline, track: usize, from: f64, to: f64) {
        let clip = Clip::new(
            secs(from),
            secs(to - from),
            ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        timeline.insert_clip(track, clip).unwrap();
    }

    #[test]
    fn the_webcam_goes_on_a_free_visible_track_above_the_screen() {
        let (start, end) = (secs(2.0), secs(5.0));
        let mut timeline = Timeline::with_tracks(6);
        timeline.tracks[1].locked = true;
        timeline.tracks[2].hidden = true;
        timeline.tracks[3].magnetic = true;
        busy(&mut timeline, 4, 4.0, 6.0);
        assert_eq!(
            webcam_track(&timeline.tracks, start, end, "Camera"),
            Some(5)
        );
        // A muted track shows pictures.
        timeline.tracks[5].muted = true;
        assert_eq!(
            webcam_track(&timeline.tracks, start, end, "Camera"),
            Some(5)
        );
        assert_eq!(
            webcam_track(&timeline.tracks, start, secs(4.0), "Camera"),
            Some(4)
        );
        busy(&mut timeline, 5, 0.0, 3.0);
        assert_eq!(webcam_track(&timeline.tracks, start, end, "Camera"), None);
        // The lowest track holds the screen.
        assert_eq!(
            webcam_track(&Timeline::with_tracks(1).tracks, start, end, "Camera"),
            None
        );
    }

    #[test]
    fn recorded_sound_goes_on_a_track_that_plays_it() {
        let (start, end) = (secs(2.0), secs(5.0));
        let mut timeline = Timeline::with_tracks(7);
        timeline.tracks[1].locked = true;
        timeline.tracks[2].muted = true;
        timeline.tracks[3].hidden = true;
        timeline.tracks[4].magnetic = true;
        busy(&mut timeline, 5, 4.0, 7.0);
        let track = |timeline: &Timeline, end| {
            recorded_sound_track(&timeline.tracks, start, end, "Microphone")
        };
        assert_eq!(track(&timeline, end), Some(6));
        assert_eq!(track(&timeline, secs(4.0)), Some(5), "free before the clip");
        timeline.tracks[6].muted = true;
        assert_eq!(track(&timeline, end), None);
        // The lowest track holds the screen.
        assert_eq!(track(&Timeline::with_tracks(1), end), None);
        // Music tracks: one that ducks under speech, one turned down.
        let mut timeline = Timeline::with_tracks(4);
        timeline.tracks[1].ducking = Some(Default::default());
        timeline.tracks[2].volume = 0.3;
        assert_eq!(track(&timeline, end), Some(3));
    }

    #[test]
    fn parts_prefer_the_track_named_after_them_and_skip_other_names() {
        let (start, end) = (secs(2.0), secs(5.0));
        let mut timeline = Timeline::with_tracks(5);
        timeline.tracks[1].name = Some("Intro titles".into());
        timeline.tracks[2].name = Some("System audio".into());
        timeline.tracks[4].name = Some("Microphone".into());
        let sound =
            |timeline: &Timeline, name| recorded_sound_track(&timeline.tracks, start, end, name);
        assert_eq!(
            sound(&timeline, "Microphone"),
            Some(4),
            "its own name first"
        );
        assert_eq!(sound(&timeline, "System audio"), Some(2));
        assert_eq!(sound(&timeline, "Audio"), Some(3), "then an unnamed track");
        assert_eq!(
            webcam_track(&timeline.tracks, start, end, "Camera"),
            Some(3),
            "never a track named after something else"
        );
        busy(&mut timeline, 4, 0.0, 3.0);
        assert_eq!(
            sound(&timeline, "Microphone"),
            Some(3),
            "its own track is busy"
        );
        busy(&mut timeline, 3, 4.0, 6.0);
        assert_eq!(sound(&timeline, "Microphone"), None);
        assert_eq!(webcam_track(&timeline.tracks, start, end, "Camera"), None);
    }

    #[test]
    fn narration_goes_on_the_lowest_free_track_that_plays_it() {
        let (start, end) = (secs(1.0), secs(3.0));
        let mut timeline = Timeline::with_tracks(5);
        busy(&mut timeline, 0, 0.0, 10.0);
        timeline.tracks[1].muted = true;
        timeline.tracks[2].locked = true;
        timeline.tracks[3].magnetic = true;
        assert_eq!(narration_track(&timeline.tracks, start, end), Some(4));
        // A hidden track still plays its sound.
        timeline.tracks[4].hidden = true;
        assert_eq!(narration_track(&timeline.tracks, start, end), Some(4));
        busy(&mut timeline, 4, 2.5, 4.0);
        assert_eq!(narration_track(&timeline.tracks, start, end), None);
        assert_eq!(
            narration_track(&timeline.tracks, secs(4.0), secs(9.0)),
            Some(4)
        );
        // An empty project: the first track.
        assert_eq!(
            narration_track(&Timeline::with_tracks(1).tracks, start, end),
            Some(0)
        );
    }

    #[test]
    fn narration_stays_off_music_tracks() {
        let (start, end) = (secs(8.5), secs(9.5));
        // Music on the lowest track ends at 8 s; the voice comes after it.
        let mut timeline = Timeline::with_tracks(3);
        busy(&mut timeline, 0, 0.0, 8.0);
        timeline.tracks[0].ducking = Some(Default::default());
        // A track turned down for background sound.
        timeline.tracks[1].volume = 0.3;
        assert_eq!(narration_track(&timeline.tracks, start, end), Some(2));
        timeline.tracks[2].ducking = Some(Default::default());
        assert_eq!(narration_track(&timeline.tracks, start, end), None);
    }
}
