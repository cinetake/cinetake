//! Lightweight marker recovery without decoding cursor images or keeping samples.

use std::io::BufRead;
use std::path::Path;

use serde::Deserialize;

use super::CursorTrack;
use crate::Time;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingMarker {
    pub t: Time,
    pub label: String,
}

// Unknown fields are skipped directly by serde, including large base64 images.
#[derive(Deserialize)]
struct MarkerLine {
    kind: String,
    #[serde(default)]
    t: Option<Time>,
    #[serde(default)]
    label: String,
}

impl CursorTrack {
    /// Reads only chapter points, without allocating the cursor track's images and
    /// samples. Like the complete input reader, damaged lines are skipped.
    pub fn load_markers(path: &Path) -> std::io::Result<Vec<RecordingMarker>> {
        let file = std::fs::File::open(path)?;
        let mut markers = Vec::new();
        read_markers(std::io::BufReader::new(file), &mut markers)?;
        Ok(markers)
    }

    pub fn parse_markers(reader: impl BufRead) -> Vec<RecordingMarker> {
        let mut markers = Vec::new();
        // The tolerant parser retains readable records; disk recovery propagates
        // the same I/O failure so the application can report incomplete recovery.
        let _ = read_markers(reader, &mut markers);
        markers
    }
}

fn read_markers(
    mut reader: impl BufRead,
    markers: &mut Vec<RecordingMarker>,
) -> std::io::Result<()> {
    let result = (|| {
        let mut line = Vec::new();
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line)? == 0 {
                break;
            }
            let Ok(line) = serde_json::from_slice::<MarkerLine>(&line) else {
                continue;
            };
            if line.kind == "marker"
                && let Some(t) = line.t.filter(|t| *t >= Time::ZERO)
            {
                markers.push(RecordingMarker {
                    t,
                    label: line.label,
                });
            }
        }
        Ok(())
    })();
    markers.sort_by_key(|marker| marker.t);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Read};

    struct FailedRead;

    impl Read for FailedRead {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "read failed",
            ))
        }
    }

    #[test]
    fn disk_recovery_reports_read_errors_after_valid_records() {
        let first = br#"{"kind":"marker","t":90000,"label":"Saved"}
"#;
        let reader = io::BufReader::new(first.as_slice().chain(FailedRead));
        let mut markers = Vec::new();
        let error = read_markers(reader, &mut markers).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].label, "Saved");
    }

    #[test]
    fn tolerant_parser_keeps_valid_records_before_a_read_error() {
        let first = br#"{"kind":"marker","t":90000,"label":"Saved"}
"#;
        let reader = io::BufReader::new(first.as_slice().chain(FailedRead));
        let markers = CursorTrack::parse_markers(reader);
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].label, "Saved");
    }

    #[test]
    fn damaged_utf8_is_a_skipped_record_not_an_io_failure() {
        let bytes = b"{\"kind\":\"marker\",\"t\":90000,\"label\":\"Saved\"}\n\
            {\"kind\":\"marker\",\"t\":180000,\"label\":\"\xff\n\
            {\"kind\":\"marker\",\"t\":270000,\"label\":\"Recovered\"}\n";
        let mut markers = Vec::new();
        read_markers(bytes.as_slice(), &mut markers).unwrap();
        assert_eq!(markers.len(), 2);
        assert_eq!(markers[0].label, "Saved");
        assert_eq!(markers[1].label, "Recovered");
    }
}
