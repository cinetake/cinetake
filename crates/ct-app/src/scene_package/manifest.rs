//! Strict writer inputs for the format 1.0 recording-basic-1 profile.
//!
//! Output metadata comes from the retained render result, never project defaults.
//! Validation proves the profile contract, not codecs, actual timestamps or rights.
use serde::{Deserialize, Serialize};
use std::io;

mod fields;
#[cfg(test)]
pub(super) mod tests;
mod validate;
mod wire;

pub(crate) const MAX_SAFE: u64 = (1 << 53) - 1;
pub(crate) const MAX_DURATION: u64 = 60_963_840_000_000;
pub(crate) const MAX_MANIFEST_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const MEDIA_PATH: &str = "media/recording.mp4";
pub(crate) const LICENSE_PATH: &str = "licenses/recording.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FrameRate {
    pub num: u32,
    pub den: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AudioStream {
    pub sample_rate: u32,
    pub channels: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RecordingMetadata {
    pub width: u32,
    pub height: u32,
    /// End of the last presented output frame/sample, in flicks.
    pub duration: u64,
    pub frame_rate: FrameRate,
    /// Audio ordinals in container order, not global container stream indices.
    pub audio_streams: Vec<AudioStream>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Chapter {
    pub id: String,
    pub start: u64,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rights {
    pub redistributable: bool,
    pub license: String,
    pub source: String,
    pub attribution: Option<String>,
    /// Requires exactly one retained UTF-8 attachment at LICENSE_PATH.
    pub license_attached: bool,
}

impl Default for Rights {
    fn default() -> Self {
        Self {
            redistributable: false,
            license: "undeclared".into(),
            source: "rendered recording of the author's project".into(),
            attribution: None,
            license_attached: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ProvenanceStatus {
    #[default]
    Unknown,
    Synthetic,
    DeclaredNonSynthetic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(
    dead_code,
    reason = "Accepted provenance DTO form; the recording writer never asserts as a generator."
)]
pub(crate) enum AssertionKind {
    User,
    Generator,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Assertion {
    pub kind: AssertionKind,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub(crate) enum SegmentStream {
    Video(VideoStream),
    Audio(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum VideoStream {
    Video,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Segment {
    pub stream: SegmentStream,
    pub start: u64,
    pub duration: u64,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Provenance {
    pub status: ProvenanceStatus,
    pub reasons: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asserted_by: Option<Assertion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segments: Option<Vec<Segment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segments_complete: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReviewState {
    #[default]
    Unreviewed,
    Yes,
    No,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Reviewer {
    pub name: String,
    pub reviewed_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Disclosure {
    pub deepfake: ReviewState,
    pub youtube_gen_ai: ReviewState,
    pub reviewed_by: Option<Reviewer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecordingSpec {
    pub package_id: String,
    pub created_at: String,
    pub generator_name: String,
    pub generator_version: String,
    pub language: Option<String>,
    pub title: Option<String>,
    /// Requested range length. A partial last frame may extend media.duration.
    pub range_duration: u64,
    pub media: RecordingMetadata,
    /// Already coalesced/rebased project points. Never read from the container.
    pub chapters: Vec<Chapter>,
    pub rights: Rights,
    pub provenance: Provenance,
    pub disclosure: Disclosure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileIdentity {
    pub bytes: u64,
    pub sha256: [u8; 32],
}

impl RecordingSpec {
    pub fn validate(&self) -> io::Result<()> {
        validate::recording(self)
    }

    /// Serialize only the supported profile, with an exact computed inventory.
    pub fn to_json(
        &self,
        video: FileIdentity,
        license: Option<FileIdentity>,
    ) -> io::Result<Vec<u8>> {
        self.validate()?;
        if video.bytes == 0
            || video.bytes > MAX_SAFE
            || license.is_some_and(|f| f.bytes > MAX_SAFE)
            || self.rights.license_attached != license.is_some()
        {
            return Err(invalid("recording inventory"));
        }
        wire::encode(self, video, license)
    }
}

pub(super) fn invalid(field: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, field)
}
/// Validate declared output bounds; the caller still verifies actual encoded media.
pub(crate) fn validate_output_metadata(value: &RecordingMetadata) -> io::Result<()> {
    validate::metadata(value)
}
/// Validate rights, provenance and language as a user declared them, with the
/// rules a full recording applies, before anything is rendered or packaged.
pub(crate) fn validate_declarations(
    rights: &Rights,
    provenance: &Provenance,
    language: Option<&str>,
) -> io::Result<()> {
    validate::declarations(rights, provenance, language)
}

/// Shared explicit date-time syntax. Keep the declared offset verbatim; callers
/// decide their clock source without silently rewriting persisted identities.
pub(super) fn valid_timestamp(value: &str) -> bool {
    fields::datetime(value)
}
