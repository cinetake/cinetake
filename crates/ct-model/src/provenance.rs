//! What the source of a medium says about where its content comes from.
//!
//! The statement is the one of a Scene Package (format section 11.1), kept as it
//! was written and serialized with the member names of the package: whether the
//! content is synthetic, why, who says so, and for which parts of the file. The
//! editor does not interpret a reason: one it does not know is kept and passed on as
//! it is.
//!
//! A medium without a statement is one the editor knows nothing about. That reads
//! as [`ProvenanceStatus::Unknown`] wherever provenance is asked for, and is never
//! written as a statement of its own.

use serde::{Deserialize, Serialize};

use crate::time::Time;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub status: ProvenanceStatus,
    /// Why the content is synthetic, in the source's own words (`ai-image`,
    /// `ai-voice`, or a reason of a later version of the format).
    #[serde(default)]
    pub reasons: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asserted_by: Option<AssertedBy>,
    /// Without segments the statement covers the whole medium.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segments: Option<Vec<Segment>>,
    /// Whether the segments name every synthetic part. Where they do not, the rest
    /// of the medium is unknown, which is not synthetic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segments_complete: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProvenanceStatus {
    Synthetic,
    DeclaredNonSynthetic,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssertedBy {
    pub kind: Asserter,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Asserter {
    Generator,
    User,
}

/// A part of one stream of the medium, in the medium's own time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub stream: Stream,
    pub start: Time,
    pub duration: Time,
    #[serde(default)]
    pub reasons: Vec<String>,
}

/// The picture of a medium, or one of its audio streams by its ordinal among the
/// audio streams. Written as `"video"` or as the ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Video,
    Audio(u8),
}

impl Serialize for Stream {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Stream::Video => serializer.serialize_str("video"),
            Stream::Audio(ordinal) => serializer.serialize_u8(*ordinal),
        }
    }
}

impl<'de> Deserialize<'de> for Stream {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Named(String),
            Ordinal(u8),
        }
        match Written::deserialize(deserializer)? {
            Written::Named(name) if name == "video" => Ok(Stream::Video),
            Written::Named(name) => Err(serde::de::Error::custom(format!(
                "unknown provenance stream {name:?}"
            ))),
            Written::Ordinal(ordinal) => Ok(Stream::Audio(ordinal)),
        }
    }
}

impl Provenance {
    /// The reasons that apply where `stream` of the medium is used from `start` to
    /// `end` of the medium's time: none unless the statement is `synthetic`; all of
    /// them when it has no segments; else those of the synthetic segments of that
    /// stream the range meets. What lies outside the segments is not synthetic by
    /// this statement, also where they are not complete: it is unknown there.
    pub fn reasons_within(&self, stream: Stream, start: Time, end: Time) -> Vec<&str> {
        if self.status != ProvenanceStatus::Synthetic {
            return Vec::new();
        }
        let Some(segments) = &self.segments else {
            return self.reasons.iter().map(String::as_str).collect();
        };
        segments
            .iter()
            .filter(|segment| {
                segment.stream == stream
                    && segment.start < end
                    && i128::from(segment.start.0) + i128::from(segment.duration.0)
                        > i128::from(start.0)
            })
            .flat_map(|segment| segment.reasons.iter().map(String::as_str))
            .collect()
    }

    /// A persisted statement must carry enough information to reproduce its marking.
    pub fn validate(&self) -> Result<(), String> {
        if self.reasons.len() > 32
            || self.reasons.iter().enumerate().any(|(i, reason)| {
                let bytes = reason.as_bytes();
                bytes.len() > 32
                    || !bytes.first().is_some_and(u8::is_ascii_lowercase)
                    || !bytes
                        .iter()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
                    || self.reasons[..i].contains(reason)
            })
        {
            return Err("invalid provenance reason list".into());
        }
        if self.segments.as_ref().is_some_and(Vec::is_empty) {
            return Err("a provenance segment list must contain a segment".into());
        }
        if self.segments_complete.is_some() && self.segments.is_none() {
            return Err("provenance completeness requires segments".into());
        }
        match self.status {
            ProvenanceStatus::Synthetic
                if self.reasons.is_empty() || self.asserted_by.is_none() =>
            {
                return Err("synthetic provenance needs reasons and an assertion".into());
            }
            ProvenanceStatus::DeclaredNonSynthetic if self.asserted_by.is_none() => {
                return Err("declared non-synthetic provenance needs an assertion".into());
            }
            ProvenanceStatus::DeclaredNonSynthetic | ProvenanceStatus::Unknown
                if !self.reasons.is_empty() || self.segments.is_some() =>
            {
                return Err("only synthetic provenance can carry reasons or segments".into());
            }
            _ => {}
        }
        for segment in self.segments.iter().flatten() {
            if segment.reasons.is_empty()
                || !segment.reasons.iter().all(|r| self.reasons.contains(r))
            {
                return Err("a provenance segment needs reasons from its medium".into());
            }
            if segment.start < Time::ZERO || segment.duration <= Time::ZERO {
                return Err("a provenance segment needs a start and a length".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stated() -> Provenance {
        Provenance {
            status: ProvenanceStatus::Synthetic,
            reasons: vec!["ai-image".into(), "ai-future".into(), "ai-voice".into()],
            asserted_by: Some(AssertedBy {
                kind: Asserter::Generator,
                name: "Example 1.0".into(),
            }),
            segments: Some(vec![
                Segment {
                    stream: Stream::Video,
                    start: Time(100),
                    duration: Time(50),
                    reasons: vec!["ai-image".into()],
                },
                Segment {
                    stream: Stream::Audio(1),
                    start: Time(0),
                    duration: Time(10),
                    reasons: vec!["ai-voice".into()],
                },
            ]),
            segments_complete: Some(false),
        }
    }

    #[test]
    fn a_statement_is_written_with_the_package_member_names_and_read_back() {
        let text = serde_json::to_string(&stated()).unwrap();
        assert_eq!(
            text,
            concat!(
                r#"{"status":"synthetic","reasons":["ai-image","ai-future","ai-voice"],"#,
                r#""assertedBy":{"kind":"generator","name":"Example 1.0"},"#,
                r#""segments":[{"stream":"video","start":100,"duration":50,"reasons":["ai-image"]},"#,
                r#"{"stream":1,"start":0,"duration":10,"reasons":["ai-voice"]}],"#,
                r#""segmentsComplete":false}"#
            )
        );
        assert_eq!(serde_json::from_str::<Provenance>(&text).unwrap(), stated());
        // The shortest statement, and what is no statement.
        let unknown: Provenance = serde_json::from_str(r#"{"status":"unknown"}"#).unwrap();
        assert_eq!(unknown.status, ProvenanceStatus::Unknown);
        assert!(unknown.reasons.is_empty() && unknown.segments.is_none());
        assert_eq!(
            serde_json::to_string(&unknown).unwrap(),
            r#"{"status":"unknown","reasons":[]}"#
        );
        for wrong in [
            r#"{"status":"maybe"}"#,
            r#"{"status":"synthetic","segments":[{"stream":"audio","start":0,"duration":1}]}"#,
            r#"{"reasons":[]}"#,
        ] {
            assert!(
                serde_json::from_str::<Provenance>(wrong).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn reasons_apply_inside_synthetic_segments_of_the_stream_only() {
        let stated = stated();
        let within = |stream, start, end| stated.reasons_within(stream, Time(start), Time(end));
        assert_eq!(within(Stream::Video, 0, 100), [] as [&str; 0]);
        assert_eq!(within(Stream::Video, 0, 101), ["ai-image"]);
        assert_eq!(within(Stream::Video, 149, 150), ["ai-image"]);
        assert_eq!(within(Stream::Video, 150, 400), [] as [&str; 0]);
        assert_eq!(within(Stream::Audio(1), 0, 1), ["ai-voice"]);
        assert_eq!(within(Stream::Audio(0), 0, 1), [] as [&str; 0]);
        // Without segments the statement covers the whole medium.
        let whole = Provenance {
            segments: None,
            segments_complete: None,
            ..stated.clone()
        };
        assert_eq!(
            whole.reasons_within(Stream::Audio(0), Time(5), Time(6)),
            ["ai-image", "ai-future", "ai-voice"]
        );
        // Only a synthetic statement has reasons that count.
        for status in [
            ProvenanceStatus::Unknown,
            ProvenanceStatus::DeclaredNonSynthetic,
        ] {
            let other = Provenance {
                status,
                ..whole.clone()
            };
            assert!(
                other
                    .reasons_within(Stream::Video, Time(0), Time(1))
                    .is_empty()
            );
        }
        assert!(stated.validate().is_ok());
        let mut empty = stated.clone();
        empty.segments.as_mut().unwrap()[0].duration = Time(0);
        assert!(empty.validate().is_err());
    }
}
