//! Shared acceptance oracle for generated and native common-container recordings.
//!
//! Packet PTS are checked before decoder normalization. A decoder alone cannot
//! prove that the webcam and microphone began on the screen's recording clock.

use std::path::Path;

use ct_model::{Time, media::stream_title};

#[path = "recording_oracle/audio.rs"]
mod audio;

#[derive(Clone, Copy)]
pub struct Recorded<'a> {
    pub path: &'a Path,
    pub legacy_webcam: Option<&'a Path>,
    pub duration: Time,
}

#[derive(Debug)]
pub struct CameraReport {
    pub stream_index: usize,
    pub size: [u32; 2],
    pub first_pixel: [u8; 4],
    pub last_pixel: [u8; 4],
}

#[derive(Clone, Copy)]
struct Span {
    first: f64,
    end: f64,
}

/// The native two-second smoke test's original acceptance thresholds. Matroska
/// rounds packet timestamps to milliseconds; this allowance is not a wider
/// camera cadence or end-alignment budget.
const START_LIMIT: f64 = 1.0 / 30.0 + 0.001;
const END_LIMIT: f64 = 0.1;
const CAMERA_GAP_LIMIT: f64 = 0.2;

pub fn check(recording: Recorded<'_>) -> Result<CameraReport, String> {
    if recording.legacy_webcam.is_some() {
        return Err("expected the webcam inside the common recording".into());
    }
    let duration = recording.duration.as_seconds();
    if !duration.is_finite() || !(0.1..=10.0).contains(&duration) {
        return Err("this bounded acceptance oracle expects a 0.1–10 second take".into());
    }
    let info = ct_media::probe(recording.path).map_err(|error| error.to_string())?;
    let video = |title: &str| {
        let found: Vec<_> = info
            .video
            .iter()
            .filter(|stream| stream.title.as_deref() == Some(title))
            .collect();
        if let [stream] = found.as_slice() {
            Ok(*stream)
        } else {
            Err(format!("expected exactly one {title} video stream"))
        }
    };
    let screen = video(stream_title::SCREEN)?;
    let camera = video(stream_title::WEBCAM)?;
    let microphones: Vec<_> = info
        .audio
        .iter()
        .filter(|stream| stream.title.as_deref() == Some(stream_title::MICROPHONE))
        .collect();
    let [microphone] = microphones.as_slice() else {
        return Err("expected exactly one Microphone audio stream".into());
    };

    let spans = packet_spans(recording.path)?;
    // Keep the native test's check on every nonempty stream, including optional
    // loopback. Silent loopback is allowed; the three requested sources are not.
    for (index, title) in info
        .video
        .iter()
        .map(|stream| (stream.index, stream.title.as_deref()))
        .chain(
            info.audio
                .iter()
                .map(|stream| (stream.index, stream.title.as_deref())),
        )
    {
        if let Some(span) = spans.get(index).and_then(|span| *span)
            && span.first > START_LIMIT
        {
            return Err(format!(
                "{} starts late at {:.6} s",
                title.unwrap_or("untitled"),
                span.first
            ));
        }
    }
    let required = |index: usize, title: &str| {
        spans
            .get(index)
            .and_then(|span| *span)
            .ok_or_else(|| format!("the {title} stream has no timestamped packets"))
    };
    let screen_span = required(screen.index, stream_title::SCREEN)?;
    let camera_span = required(camera.index, stream_title::WEBCAM)?;
    let microphone_span = required(microphone.index, stream_title::MICROPHONE)?;
    if (screen_span.end - camera_span.end).abs() >= END_LIMIT {
        return Err(format!(
            "screen/webcam ends differ: {:.6}/{:.6} s",
            screen_span.end, camera_span.end
        ));
    }
    for (title, span) in [
        (stream_title::SCREEN, screen_span),
        (stream_title::WEBCAM, camera_span),
        (stream_title::MICROPHONE, microphone_span),
    ] {
        if (span.end - duration).abs() >= END_LIMIT {
            return Err(format!(
                "{title} ends at {:.6} s, recorded duration is {duration:.6} s",
                span.end
            ));
        }
    }
    audio::check_microphone(recording.path, microphone.index, duration)?;

    // Explicit stream selection is essential: FFmpeg's "best" video can be the
    // higher-resolution screen, independently of title or container stream order.
    let mut decoder = ct_media::VideoDecoder::open(recording.path, Some(camera.index))
        .map_err(|error| error.to_string())?;
    let mut times = Vec::new();
    let mut first_pixel = None;
    let mut last_pixel = None;
    let limit = (duration * 240.0).ceil() as usize + 2;
    while let Some(frame) = decoder.next_frame().map_err(|error| error.to_string())? {
        if times.len() >= limit {
            return Err("camera decode exceeded the bounded frame budget".into());
        }
        if [frame.width, frame.height] != [camera.width, camera.height] {
            return Err("decoded camera geometry differs from its named stream".into());
        }
        let pixel = frame.pixel(frame.width / 2, frame.height / 2);
        first_pixel.get_or_insert(pixel);
        last_pixel = Some(pixel);
        times.push(frame.pts.as_seconds());
    }
    // A one-picture camera previously passed a maximum-over-empty-list check.
    if times.len() < 2 {
        return Err("the webcam must deliver at least two decoded pictures".into());
    }
    for pair in times.windows(2) {
        let gap = pair[1] - pair[0];
        if gap <= 0.0 || gap >= CAMERA_GAP_LIMIT {
            return Err(format!("webcam cadence gap is {gap:.6} s"));
        }
    }
    Ok(CameraReport {
        stream_index: camera.index,
        size: [camera.width, camera.height],
        first_pixel: first_pixel.expect("at least two decoded pictures"),
        last_pixel: last_pixel.expect("at least two decoded pictures"),
    })
}

fn packet_spans(path: &Path) -> Result<Vec<Option<Span>>, String> {
    ct_media::init();
    let mut input = ct_media::ffmpeg::format::input(path).map_err(|error| error.to_string())?;
    let mut spans: Vec<Option<Span>> = vec![None; input.nb_streams() as usize];
    for (number, (stream, packet)) in input.packets().enumerate() {
        if number >= 100_000 {
            return Err("recording exceeded the bounded packet budget".into());
        }
        let Some(pts) = packet.pts() else { continue };
        let base = stream.time_base();
        let unit = base.numerator() as f64 / base.denominator() as f64;
        let start = pts as f64 * unit;
        let end = start + packet.duration().max(0) as f64 * unit;
        let entry = &mut spans[stream.index()];
        *entry = Some(match *entry {
            Some(previous) => Span {
                first: previous.first.min(start),
                end: previous.end.max(end),
            },
            None => Span { first: start, end },
        });
    }
    Ok(spans)
}
