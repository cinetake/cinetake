//! Cursor and input data recorded next to a screen recording.
//!
//! The recorder captures the screen *without* the cursor and logs the cursor
//! separately, so cursor size, highlights, click effects and smoothing can be changed
//! after recording. The file is JSON Lines, written incrementally: a crash loses at
//! most the last partial line.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::time::Time;

mod checked_click;
mod click_events;
pub use checked_click::parse_checked_click_record;
mod markers;
pub use markers::RecordingMarker;
#[cfg(test)]
mod markers_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// One line of the cursor file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum CursorRecord {
    Header {
        version: u32,
        /// Size of the recorded area in pixels.
        width: u32,
        height: u32,
    },
    /// A cursor shape; `rgba` is base64-encoded straight-alpha RGBA.
    Image {
        id: u32,
        width: u32,
        height: u32,
        hotspot: [i32; 2],
        rgba: String,
    },
    /// Cursor position in recorded-area pixels at time `t` (recording time).
    Move {
        t: Time,
        x: f32,
        y: f32,
        image: u32,
        #[serde(default = "visible_default")]
        visible: bool,
    },
    Click {
        t: Time,
        x: f32,
        y: f32,
        button: MouseButton,
        down: bool,
    },
    Key {
        t: Time,
        /// Human-readable combination, e.g. "Ctrl+Shift+S".
        keys: String,
    },
    /// An explicitly requested chapter point on the recording's source clock.
    Marker {
        t: Time,
        #[serde(default)]
        label: String,
    },
    /// Editable screen drawings on the same pause-aware recording clock.
    Drawing {
        t: Time,
        event: crate::recording_drawing::DrawingEvent,
    },
}

fn visible_default() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq)]
pub struct CursorImage {
    pub width: u32,
    pub height: u32,
    pub hotspot: [i32; 2],
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorSample {
    pub t: Time,
    pub x: f32,
    pub y: f32,
    pub image: u32,
    pub visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Click {
    pub t: Time,
    pub x: f32,
    pub y: f32,
    pub button: MouseButton,
    pub down: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyPress {
    pub t: Time,
    pub keys: String,
}

/// Parsed cursor file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CursorTrack {
    pub size: [u32; 2],
    pub images: HashMap<u32, CursorImage>,
    /// Sorted by time.
    pub samples: Vec<CursorSample>,
    pub clicks: Vec<Click>,
    pub keys: Vec<KeyPress>,
    /// Explicit recording-time markers, sorted by time; coincident points stay distinct.
    pub markers: Vec<RecordingMarker>,
}

impl CursorTrack {
    /// Reads a cursor file, skipping a damaged last line (interrupted recording).
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let file = std::fs::File::open(path)?;
        Ok(Self::parse(std::io::BufReader::new(file)))
    }

    pub fn parse(reader: impl BufRead) -> Self {
        use base64::Engine;
        let mut track = CursorTrack::default();
        for line in reader.lines().map_while(Result::ok) {
            let Ok(record) = serde_json::from_str::<CursorRecord>(&line) else {
                continue;
            };
            match record {
                CursorRecord::Header { width, height, .. } => track.size = [width, height],
                CursorRecord::Image {
                    id,
                    width,
                    height,
                    hotspot,
                    rgba,
                } => {
                    if let Ok(rgba) = base64::engine::general_purpose::STANDARD.decode(rgba)
                        && rgba.len() == (width * height * 4) as usize
                    {
                        track.images.insert(
                            id,
                            CursorImage {
                                width,
                                height,
                                hotspot,
                                rgba,
                            },
                        );
                    }
                }
                CursorRecord::Move {
                    t,
                    x,
                    y,
                    image,
                    visible,
                } => track.samples.push(CursorSample {
                    t,
                    x,
                    y,
                    image,
                    visible,
                }),
                CursorRecord::Click {
                    t,
                    x,
                    y,
                    button,
                    down,
                } => track.clicks.push(Click {
                    t,
                    x,
                    y,
                    button,
                    down,
                }),
                CursorRecord::Key { t, keys } => track.keys.push(KeyPress { t, keys }),
                CursorRecord::Drawing { .. } => {}
                CursorRecord::Marker { t, label } => {
                    if t >= Time::ZERO {
                        track.markers.push(RecordingMarker { t, label });
                    }
                }
            }
        }
        track.samples.sort_by_key(|s| s.t);
        track.clicks.sort_by_key(|c| c.t);
        track.markers.sort_by_key(|marker| marker.t);
        track
    }

    /// Cursor state at time `t` (linear interpolation between samples).
    pub fn at(&self, t: Time) -> Option<CursorSample> {
        let i = self.samples.partition_point(|s| s.t <= t);
        if i == 0 {
            return self.samples.first().copied();
        }
        let a = self.samples[i - 1];
        let Some(b) = self.samples.get(i) else {
            return Some(a);
        };
        let span = (b.t - a.t).ticks() as f32;
        let f = if span > 0.0 {
            (t - a.t).ticks() as f32 / span
        } else {
            0.0
        };
        Some(CursorSample {
            t,
            x: a.x + (b.x - a.x) * f,
            y: a.y + (b.y - a.y) * f,
            image: a.image,
            visible: a.visible,
        })
    }
}

/// Writes cursor records line by line.
pub struct CursorWriter<W: Write> {
    out: W,
    failure: Option<(std::io::ErrorKind, String)>,
}

impl<W: Write> CursorWriter<W> {
    pub fn new(mut out: W, width: u32, height: u32) -> std::io::Result<Self> {
        let header = CursorRecord::Header {
            version: 1,
            width,
            height,
        };
        writeln!(
            out,
            "{}",
            serde_json::to_string(&header).map_err(std::io::Error::other)?
        )?;
        Ok(Self { out, failure: None })
    }

    pub fn write(&mut self, record: &CursorRecord) -> std::io::Result<()> {
        self.check_failure()?;
        let result = writeln!(
            self.out,
            "{}",
            serde_json::to_string(record).map_err(std::io::Error::other)?
        );
        self.remember_failure(result)
    }

    pub fn image(&mut self, id: u32, image: &CursorImage) -> std::io::Result<()> {
        use base64::Engine;
        self.write(&CursorRecord::Image {
            id,
            width: image.width,
            height: image.height,
            hotspot: image.hotspot,
            rgba: base64::engine::general_purpose::STANDARD.encode(&image.rgba),
        })
    }

    pub fn flush(&mut self) -> std::io::Result<()> {
        self.check_failure()?;
        let result = self.out.flush();
        self.remember_failure(result)
    }

    fn check_failure(&self) -> std::io::Result<()> {
        match &self.failure {
            Some((kind, message)) => Err(std::io::Error::new(*kind, message.clone())),
            None => Ok(()),
        }
    }

    fn remember_failure(&mut self, result: std::io::Result<()>) -> std::io::Result<()> {
        // A partial JSONL write can join the next object onto a malformed line.
        // Never acknowledge later masks after the shared input log has failed.
        if let Err(error) = &result {
            self.failure = Some((error.kind(), error.to_string()));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_interpolation() {
        let mut buf = Vec::new();
        {
            let mut w = CursorWriter::new(&mut buf, 1920, 1080).unwrap();
            w.image(
                1,
                &CursorImage {
                    width: 1,
                    height: 1,
                    hotspot: [0, 0],
                    rgba: vec![1, 2, 3, 4],
                },
            )
            .unwrap();
            w.write(&CursorRecord::Move {
                t: Time::ZERO,
                x: 0.0,
                y: 0.0,
                image: 1,
                visible: true,
            })
            .unwrap();
            w.write(&CursorRecord::Move {
                t: Time::from_seconds(1.0),
                x: 100.0,
                y: 50.0,
                image: 1,
                visible: true,
            })
            .unwrap();
            w.write(&CursorRecord::Click {
                t: Time::from_millis(500),
                x: 50.0,
                y: 25.0,
                button: MouseButton::Left,
                down: true,
            })
            .unwrap();
            w.write(&CursorRecord::Key {
                t: Time::from_millis(700),
                keys: "Ctrl+S".into(),
            })
            .unwrap();
        }
        // An interrupted last line is ignored.
        buf.extend_from_slice(b"{\"kind\":\"move\",\"t\":");
        let track = CursorTrack::parse(buf.as_slice());
        assert_eq!(track.size, [1920, 1080]);
        assert_eq!(track.images[&1].rgba, vec![1, 2, 3, 4]);
        assert_eq!(track.samples.len(), 2);
        assert_eq!(track.clicks[0].button, MouseButton::Left);
        assert_eq!(track.keys[0].keys, "Ctrl+S");
        let mid = track.at(Time::from_millis(250)).unwrap();
        assert!((mid.x - 25.0).abs() < 1e-3 && (mid.y - 12.5).abs() < 1e-3);
        assert_eq!(track.at(Time::from_seconds(5.0)).unwrap().x, 100.0);
    }
}
