//! Generated BGRA pictures exercise native recording's fixed-size mux/writer path.
//! No capture API, window, microphone, camera or user media is opened.

#[path = "common/owned_recording.rs"]
mod owned_recording;

use std::{path::Path, sync::Arc};

use ct_capture::session::{SessionMux, VideoSample};
use ct_media::{
    InputFormat, MediaWriter, RateControl, VideoDecoder, VideoFrame, VideoSettings, VideoStream,
};
use ct_model::{FrameRate, Time, media::stream_title};
use owned_recording::OwnedRecording;

// Both widths exercise visible rows that are not a multiple of 32 bytes. The
// second stream also has different dimensions, so the default stream is no oracle.
const SIZES: [[u32; 2]; 2] = [[66, 50], [34, 26]];
const RED: [u8; 4] = [10, 20, 230, 255];
const BLUE: [u8; 4] = [230, 20, 10, 255];
const GREEN: [u8; 4] = [10, 230, 20, 255];
// The recording writer does not preserve alpha. Its observable unused area must
// decode as opaque black; this does not choose alpha-preserving export semantics.
const BLACK: [u8; 4] = [0, 0, 0, 255];

#[derive(Clone, Copy)]
enum Content {
    Solid([u8; 4]),
    Grid,
}

impl Content {
    fn bgra(self, x: u32, y: u32) -> [u8; 4] {
        match self {
            Self::Solid(pixel) => pixel,
            // Two-pixel cells preserve identities through the recording's chroma
            // conversion; changing rows/columns exposes an incorrect crop origin.
            Self::Grid => [
                (40 + (x / 2 * 13 + y / 2 * 7) % 160) as u8,
                (30 + (y / 2 * 19) % 160) as u8,
                (50 + (x / 2 * 11) % 160) as u8,
                255,
            ],
        }
    }
}

#[derive(Clone, Copy)]
struct Picture {
    size: [u32; 2],
    content: Content,
}

fn solid(size: [u32; 2], bgra: [u8; 4]) -> Picture {
    Picture {
        size,
        content: Content::Solid(bgra),
    }
}

fn pixels(size: [u32; 2], pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    (0..size[0] * size[1])
        .flat_map(|index| pixel(index % size[0], index / size[0]))
        .collect()
}

fn encode(path: &Path, changed: usize, pictures: &[Picture], reference: bool) {
    let rate = FrameRate::new(20, 1);
    let titles = [stream_title::SCREEN, stream_title::WEBCAM];
    let videos: Vec<_> = SIZES
        .into_iter()
        .enumerate()
        .map(|(index, [width, height])| VideoStream {
            settings: VideoSettings {
                encoder: "ffv1".into(),
                width,
                height,
                frame_rate: rate,
                rate: RateControl::Quality(0),
                keyframe_interval: Some(1),
                preset: None,
            },
            input: InputFormat::Bgra,
            title: Some(titles[index].into()),
        })
        .collect();
    let writer = MediaWriter::create_recording(path, &videos, &[]).unwrap();
    let mut mux = SessionMux::new(writer, vec![rate, rate], vec![]);
    for (frame_index, &changed_picture) in pictures.iter().enumerate() {
        for (stream_index, output_size) in SIZES.into_iter().enumerate() {
            let picture = if stream_index == changed {
                changed_picture
            } else {
                solid(output_size, [15, 100 + frame_index as u8 * 20, 190, 255])
            };
            let (size, data) = if reference {
                // Independent complete image, defined in output coordinates.
                // Every byte is provided on every reference submission, so the
                // writer's partial-copy behavior cannot manufacture its padding.
                let image = pixels(output_size, |x, y| {
                    if x < picture.size[0] && y < picture.size[1] {
                        picture.content.bgra(x, y)
                    } else {
                        BLACK
                    }
                });
                (output_size, image)
            } else {
                (
                    picture.size,
                    pixels(picture.size, |x, y| picture.content.bgra(x, y)),
                )
            };
            assert!(
                mux.video(
                    stream_index,
                    VideoSample {
                        at: Time::from_millis(frame_index as i64 * 50),
                        pixels: Arc::new(data),
                        width: size[0],
                        height: size[1],
                    },
                )
                .unwrap(),
                "the generated source picture must be accepted"
            );
        }
    }
    assert_eq!(mux.frames(), pictures.len() as u64);
    mux.finish(Time::from_millis(pictures.len() as i64 * 50))
        .unwrap();
}

fn decode(path: &Path, role: usize, count: usize) -> Vec<VideoFrame> {
    let info = ct_media::probe(path).unwrap();
    assert_eq!(info.video.len(), 2);
    assert!(info.audio.is_empty());
    let title = [stream_title::SCREEN, stream_title::WEBCAM][role];
    let stream = info
        .video
        .iter()
        .find(|stream| stream.title.as_deref() == Some(title))
        .expect("each named recording stream survives");
    assert_eq!([stream.width, stream.height], SIZES[role]);
    let mut decoder = VideoDecoder::open(path, Some(stream.index)).unwrap();
    let mut frames = Vec::new();
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert!(frames.len() < count, "unexpected extra decoded picture");
        assert_eq!([frame.width, frame.height], SIZES[role]);
        assert_eq!(frame.pts, Time::from_millis(frames.len() as i64 * 50));
        assert_eq!(frame.rgba.len(), (frame.width * frame.height * 4) as usize);
        frames.push(frame);
    }
    assert_eq!(frames.len(), count, "every submitted picture is retained");
    frames
}

fn assert_same_picture(actual: &VideoFrame, expected: &VideoFrame, role: usize, index: usize) {
    // Do not print complete image buffers when a regression fails.
    for (pixel, (actual, expected)) in actual
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(expected.rgba.as_chunks::<4>().0)
        .enumerate()
    {
        assert_eq!(
            actual,
            expected,
            "stream {role}, frame {index}, pixel ({}, {})",
            pixel % SIZES[role][0] as usize,
            pixel / SIZES[role][0] as usize,
        );
    }
}

fn check(changed: usize, pictures: &[Picture], checked_changed_frames: &[usize]) {
    let files = OwnedRecording::new();
    let actual_path = files.path();
    let reference_path = actual_path.with_file_name("reference.mkv");
    encode(&actual_path, changed, pictures, false);
    encode(&reference_path, changed, pictures, true);
    // Check the unaffected stream first, including during a genuine RED case.
    for role in [1 - changed, changed] {
        let actual = decode(&actual_path, role, pictures.len());
        let expected = decode(&reference_path, role, pictures.len());
        for (index, (actual, expected)) in actual.iter().zip(&expected).enumerate() {
            if role == changed {
                let picture = pictures[index];
                if let Content::Solid(bgra) = picture.content {
                    let rgba = expected.pixel(8, 8);
                    for (&actual, &expected) in rgba[..3].iter().zip(bgra[..3].iter().rev()) {
                        assert!(
                            actual.abs_diff(expected) <= 4,
                            "BGRA input retains its known RGB color: {rgba:?} versus {bgra:?}"
                        );
                    }
                    assert_eq!(rgba[3], 255);
                }
                if picture.size[0] < SIZES[role][0] || picture.size[1] < SIZES[role][1] {
                    assert_eq!(
                        expected.pixel(SIZES[role][0] - 1, SIZES[role][1] - 1),
                        BLACK,
                        "the independently composed reference really has opaque black padding"
                    );
                }
            }
            if role != changed || checked_changed_frames.contains(&index) {
                assert_same_picture(actual, expected, role, index);
            }
        }
    }
    files.clean();
}

#[test]
fn a_narrower_window_clears_the_previous_right_edge() {
    check(
        0,
        &[solid(SIZES[0], RED), solid([32, SIZES[0][1]], BLUE)],
        &[0, 1],
    );
}

#[test]
fn a_shorter_window_clears_the_previous_bottom_edge() {
    check(
        0,
        &[solid(SIZES[0], RED), solid([SIZES[0][0], 24], BLUE)],
        &[0, 1],
    );
}

#[test]
fn a_smaller_window_clears_both_previous_edges() {
    check(0, &[solid(SIZES[0], RED), solid([32, 24], BLUE)], &[0, 1]);
}

#[test]
fn a_smaller_second_stream_keeps_its_own_black_padding() {
    check(1, &[solid(SIZES[1], RED), solid([16, 12], BLUE)], &[0, 1]);
}

#[test]
fn a_regrown_window_replaces_the_entire_output_again() {
    // This is an independent passing control for regrowth. The intervening
    // smaller picture's padding is asserted by the four separate RED cases.
    check(
        0,
        &[
            solid(SIZES[0], RED),
            solid([32, 24], BLUE),
            solid(SIZES[0], GREEN),
        ],
        &[0, 2],
    );
}

#[test]
fn unchanged_window_dimensions_keep_every_new_picture() {
    check(
        0,
        &[
            solid(SIZES[0], RED),
            solid(SIZES[0], BLUE),
            solid(SIZES[0], GREEN),
        ],
        &[0, 1, 2],
    );
}

#[test]
fn a_larger_window_retains_the_existing_top_left_crop_policy() {
    check(
        0,
        &[
            solid(SIZES[0], RED),
            Picture {
                size: [SIZES[0][0] + 16, SIZES[0][1] + 14],
                content: Content::Grid,
            },
        ],
        &[0, 1],
    );
}

#[test]
fn alpha_preserving_rgba_keeps_source_alpha_and_pads_with_opaque_black() {
    let files = OwnedRecording::new();
    let path = files.path();
    let mut writer = MediaWriter::create_with_options(
        &path,
        Some(&VideoSettings {
            encoder: "ffv1".into(),
            width: 9,
            height: 7,
            frame_rate: FrameRate::new(10, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        }),
        None,
        &[],
        None,
        &ct_media::WriterOptions {
            mux: Some(ct_media::MuxOptions {
                container: ct_media::Container::Matroska,
                fast_start: false,
            }),
            preserve_alpha: true,
            ..Default::default()
        },
    )
    .unwrap();
    let full = [231, 17, 53, 83];
    let smaller = [19, 211, 71, 137];
    writer.write_video(&full.repeat(9 * 7), 9, 7).unwrap();
    writer.write_video(&smaller.repeat(3 * 2), 3, 2).unwrap();
    writer.finish().unwrap();

    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    for index in 0..2 {
        let frame = decoder.next_frame().unwrap().unwrap();
        assert_eq!([frame.width, frame.height], [9, 7]);
        assert_eq!(frame.pts, Time::from_millis(index * 100));
        for y in 0..7 {
            for x in 0..9 {
                let expected = if index == 0 {
                    full
                } else if x < 3 && y < 2 {
                    smaller
                } else {
                    // Missing coverage has the same explicit black semantics
                    // as recording; supplied RGBA channels stay unchanged.
                    [0, 0, 0, 255]
                };
                assert_eq!(
                    frame.pixel(x, y),
                    expected,
                    "alpha-preserving frame {index}, pixel ({x}, {y})"
                );
            }
        }
    }
    assert!(decoder.next_frame().unwrap().is_none());
    drop(decoder);
    files.clean();
}
