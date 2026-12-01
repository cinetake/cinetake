//! Read click metadata without decoding or retaining cursor images and movements.
use super::{Click, CursorTrack, MouseButton};
use crate::Time;
use serde::Deserialize;
use std::{io::BufRead, path::Path};

#[derive(Deserialize)]
struct Line {
    kind: String,
    t: Option<Time>,
    button: Option<MouseButton>,
    #[serde(default)]
    down: bool,
    #[serde(default)]
    x: f32,
    #[serde(default)]
    y: f32,
}

impl CursorTrack {
    pub fn load_clicks(path: &Path) -> std::io::Result<Vec<Click>> {
        let mut reader = std::io::BufReader::new(std::fs::File::open(path)?);
        let mut bytes = Vec::new();
        let mut clicks = Vec::new();
        loop {
            bytes.clear();
            if reader.read_until(b'\n', &mut bytes)? == 0 {
                break;
            }
            let Ok(line) = serde_json::from_slice::<Line>(&bytes) else {
                continue;
            };
            if line.kind == "click"
                && line.down
                && let (Some(t), Some(button)) = (line.t, line.button)
                && t >= Time::ZERO
            {
                clicks.push(Click {
                    t,
                    x: line.x,
                    y: line.y,
                    button,
                    down: true,
                });
            }
        }
        clicks.sort_by_key(|click| click.t);
        Ok(clicks)
    }
}
