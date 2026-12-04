//! Read-only export of saved word points and exact filler marks as timing predictions
//! for `tools/transcript_acceptance/evaluate.py`. It changes no project data and
//! applies the same word points and filler test that the transcript panel uses.
//!
//! A saved word point is one estimated moment, not an interval, so every event is a
//! `point`. Source time t maps to sample floor(t · rate) in the source clock that
//! Cinetake uses for the media, with sample 0 at source time 0.

use ct_model::Project;
use ct_model::time::TICKS_PER_SECOND;
use serde::Deserialize;
use serde_json::{Value, json};

use super::filler_candidates;

pub const PRODUCER: &str = "cinetake-saved-word-points-v1";

/// One held-out window from a freeze record. Other freeze fields are ignored, and
/// the record carries no annotation.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub id: String,
    pub recording_id: String,
    pub source_sha256: String,
    pub stream_index: usize,
    pub language: String,
    pub sample_rate_hz: u32,
    pub span: [i64; 2],
}

#[derive(Debug, Deserialize)]
struct Freeze {
    clips: Vec<Window>,
}

pub fn windows(freeze: &[u8]) -> Result<Vec<Window>, String> {
    let freeze: Freeze = serde_json::from_slice(freeze)
        .map_err(|error| format!("invalid freeze record: {error}"))?;
    if freeze.clips.is_empty() {
        return Err("the freeze record lists no clips".into());
    }
    Ok(freeze.clips)
}

fn sample(ticks: i64, rate: u32) -> i64 {
    // |ticks| < 2^63 and rate < 2^32, so the product fits in i128 and the quotient in i64.
    (i128::from(ticks) * i128::from(rate)).div_euclid(i128::from(TICKS_PER_SECOND)) as i64
}

/// Builds a version-2 prediction document for every window, or refuses when a
/// window has no single matching saved transcript in its declared language.
pub fn predictions(project: &Project, windows: &[Window]) -> Result<Value, String> {
    let mut clips = Vec::with_capacity(windows.len());
    let mut skipped = 0_usize;
    for window in windows {
        let [start, end] = window.span;
        if start >= end || window.sample_rate_hz == 0 {
            return Err(format!("{}: invalid window", window.id));
        }
        let mut matches = project.transcripts.records().iter().filter(|record| {
            record.analysis.fingerprint.sha256 == window.source_sha256
                && record.stream.index == window.stream_index
        });
        let record = matches
            .next()
            .ok_or_else(|| format!("{}: no saved transcript for this source stream", window.id))?;
        if matches.next().is_some() {
            return Err(format!(
                "{}: more than one saved transcript matches",
                window.id
            ));
        }
        let language = &record.analysis.provenance.language;
        if language != &window.language {
            return Err(format!(
                "{}: transcript language {language} differs from {}",
                window.id, window.language
            ));
        }
        let mut events = Vec::new();
        for (index, id) in record.word_ids.iter().enumerate() {
            let (Ok(point), Some(text)) = (record.word_point(id), record.word_text(id)) else {
                skipped += 1;
                continue;
            };
            let at = sample(point.ticks(), window.sample_rate_hz);
            if at < start || at >= end {
                continue;
            }
            events.push(json!({"id": format!("w{index}"), "kind": "word", "point": at}));
            if filler_candidates::is_candidate(language, text) {
                events.push(json!({"id": format!("f{index}"), "kind": "filler", "point": at}));
            }
        }
        clips.push(json!({
            "id": window.id,
            "recording_id": window.recording_id,
            "stream_index": window.stream_index,
            "language": window.language,
            "sample_rate_hz": window.sample_rate_hz,
            "span": window.span,
            "events": events,
            "refusals": [],
        }));
    }
    if skipped > 0 {
        log::warn!("{skipped} saved word points could not be mapped and were left out");
    }
    Ok(json!({"version": 2, "producer": PRODUCER, "clips": clips}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::media::AudioStreamInfo;
    use ct_model::transcript::*;
    use ct_model::{MediaId, Time};

    const SOURCE: &str = "1111111111111111111111111111111111111111111111111111111111111111";

    fn record(language: &str, text: &str) -> SourceTranscript {
        // Three space-separated words at native points 0.5 s, 1.0 s and 1.5 s.
        let mut spans = Vec::new();
        let mut start = 0_u32;
        for word in text.split(' ') {
            let end = start + word.len() as u32;
            spans.push((start, end));
            start = end + 1;
        }
        assert_eq!(spans.len(), 3);
        SourceTranscript::new_with_word_ids(
            TranscriptId::from_bytes([1; 16]).unwrap(),
            MediaId(1),
            AudioStreamInfo {
                index: 2,
                sample_rate: 16000,
                channels: 1,
                codec: "synthetic".into(),
                bit_rate: None,
                title: None,
            },
            TranscriptAnalysis {
                fingerprint: FileFingerprint {
                    sha256: SOURCE.into(),
                    bytes: 1,
                },
                provenance: TranscriptProvenance {
                    language: language.into(),
                    engine_revision: "a".repeat(40),
                    helper_build: "b".repeat(64),
                    model_sha256: "c".repeat(64),
                    vad_sha256: "d".repeat(64),
                    decoder_policy: "synthetic".into(),
                    recognition_policy: "synthetic-word-points".into(),
                },
                timing: TranscriptTiming {
                    rate: 16000,
                    precision: TranscriptTimingPrecision::Exact,
                    source_origin: Time::ZERO,
                    source_frames: 32000,
                    retained_start: 0,
                    retained_end: 32000,
                    requested_start: Time::ZERO,
                    requested_end: Time::from_millis(2000),
                },
                segments: vec![TranscriptSegmentData {
                    start_sample: 0,
                    end_sample: 30400,
                    original_text: text.into(),
                    reviewed_text: "reviewed text never changes the export".into(),
                }],
                word_points: Some(TranscriptWordPoints {
                    method: TranscriptWordPointMethod::DtwFirstLexicalTokenV1,
                    anchors: spans
                        .into_iter()
                        .enumerate()
                        .map(|(index, (byte_start, byte_end))| TranscriptWordPointData {
                            segment_index: 0,
                            byte_start,
                            byte_end,
                            island_start_sample: 0,
                            island_end_sample: 32000,
                            native_point_cs: 50 * (index as i64 + 1),
                            token_id: index as u32,
                        })
                        .collect(),
                }),
            },
            vec![TranscriptSegmentId::from_bytes([2; 16]).unwrap()],
            (0..3)
                .map(|n| TranscriptWordId::from_bytes([4 + n; 16]).unwrap())
                .collect(),
        )
        .unwrap()
    }

    fn project(record: SourceTranscript) -> Project {
        let mut project = Project::default();
        project.transcripts.upsert(record, false).unwrap();
        project
    }

    fn window(language: &str, rate: u32, span: [i64; 2]) -> Window {
        Window {
            id: "clip-1".into(),
            recording_id: "rec-1".into(),
            source_sha256: SOURCE.into(),
            stream_index: 2,
            language: language.into(),
            sample_rate_hz: rate,
            span,
        }
    }

    #[test]
    fn saved_points_and_exact_fillers_become_points_inside_each_window() {
        let project = project(record("en", "red um blue"));
        let before = project.clone();
        let value = predictions(
            &project,
            &[window("en", 16000, [0, 20000]), {
                let mut wide = window("en", 48000, [0, 96000]);
                wide.id = "clip-2".into();
                wide
            }],
        )
        .unwrap();
        assert_eq!(project, before);
        assert_eq!(value["version"], 2);
        assert_eq!(value["producer"], PRODUCER);
        let first = &value["clips"][0]["events"];
        assert_eq!(
            first,
            &json!([
                {"id": "w0", "kind": "word", "point": 8000},
                {"id": "w1", "kind": "word", "point": 16000},
                {"id": "f1", "kind": "filler", "point": 16000},
            ])
        );
        let points: Vec<_> = value["clips"][1]["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["point"].as_i64().unwrap())
            .collect();
        assert_eq!(points, [24000, 48000, 48000, 72000]);
        assert_eq!(value["clips"][1]["span"], json!([0, 96000]));
    }

    #[test]
    fn german_marks_follow_the_panel_rule() {
        let project = project(record("de", "ja ähm gut"));
        let value = predictions(&project, &[window("de", 16000, [0, 32000])]).unwrap();
        let kinds: Vec<_> = value["clips"][0]["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(kinds, ["w0", "w1", "f1", "w2"]);
    }

    #[test]
    fn missing_or_mismatched_transcripts_refuse() {
        let project = project(record("en", "red um blue"));
        let error = predictions(&project, &[window("de", 16000, [0, 32000])]).unwrap_err();
        assert!(error.contains("language"), "{error}");
        let mut other = window("en", 16000, [0, 32000]);
        other.stream_index = 3;
        let error = predictions(&project, &[other]).unwrap_err();
        assert!(error.contains("no saved transcript"), "{error}");
        assert!(predictions(&project, &[window("en", 16000, [5, 5])]).is_err());
    }

    #[test]
    fn freeze_windows_parse_without_annotations() {
        let freeze = json!({
            "version": 1, "gates": {}, "clips": [{
                "id": "c", "recording_id": "r", "source_sha256": SOURCE, "stream_index": 2,
                "language": "en", "sample_rate_hz": 16000, "span": [-5, 10],
            }],
        });
        let parsed = windows(&serde_json::to_vec(&freeze).unwrap()).unwrap();
        assert_eq!(parsed[0].span, [-5, 10]);
        let mut labelled = freeze.clone();
        labelled["clips"][0]["events"] = json!([]);
        assert!(windows(&serde_json::to_vec(&labelled).unwrap()).is_err());
        assert!(windows(br#"{"clips": []}"#).is_err());
    }

    #[test]
    fn command_reads_a_saved_project_and_never_replaces_output() {
        let dir = tempfile::tempdir().unwrap();
        let project_path = dir.path().join("speech.ctproj");
        project(record("en", "red um blue"))
            .save(&project_path)
            .unwrap();
        let saved = std::fs::read(&project_path).unwrap();
        let freeze_path = dir.path().join("freeze.json");
        let freeze = json!({"version": 1, "clips": [{
            "id": "c", "recording_id": "r", "source_sha256": SOURCE, "stream_index": 2,
            "language": "en", "sample_rate_hz": 16000, "span": [0, 32000],
        }]});
        std::fs::write(&freeze_path, serde_json::to_vec(&freeze).unwrap()).unwrap();
        let output = dir.path().join("predictions.json");
        let args: Vec<String> = [&freeze_path, &project_path, &output]
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        assert_eq!(crate::cli::word_timing::run(&args), 0);
        let written = std::fs::read(&output).unwrap();
        let value: Value = serde_json::from_slice(&written).unwrap();
        assert_eq!(value["clips"][0]["events"].as_array().unwrap().len(), 4);
        assert_eq!(crate::cli::word_timing::run(&args), 2);
        assert_eq!(std::fs::read(&output).unwrap(), written);
        assert_eq!(std::fs::read(&project_path).unwrap(), saved);
        assert_eq!(crate::cli::word_timing::run(&args[..2]), 2);
    }

    #[test]
    fn negative_source_time_floors_toward_earlier_samples() {
        assert_eq!(sample(-1, 16000), -1);
        assert_eq!(sample(TICKS_PER_SECOND, 16000), 16000);
        assert_eq!(sample(TICKS_PER_SECOND - 1, 16000), 15999);
    }
}
