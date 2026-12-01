//! Explicit session profile; no persistence, model acquisition or fallback.
use super::{
    JOB_LIMIT, MAX_FRAMES, MODEL_BYTES, MODEL_SHA, release_identity, word_release_identity,
};
use ct_engine::transcription::RequestLimit;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModelProfile {
    #[default]
    SmallQ8,
    LargeV3TurboQ8,
    TurboWordPoints,
}

impl ModelProfile {
    pub const fn model_name(self) -> &'static str {
        match self {
            Self::SmallQ8 => "ggml-small-q8_0.bin",
            Self::LargeV3TurboQ8 | Self::TurboWordPoints => "ggml-large-v3-turbo-q8_0.bin",
        }
    }

    pub const fn model_bytes(self) -> u64 {
        match self {
            Self::SmallQ8 => MODEL_BYTES,
            Self::LargeV3TurboQ8 | Self::TurboWordPoints => 874_188_075,
        }
    }

    pub const fn model_sha(self) -> &'static str {
        match self {
            Self::SmallQ8 => MODEL_SHA,
            Self::LargeV3TurboQ8 | Self::TurboWordPoints => {
                "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1"
            }
        }
    }

    pub const fn max_frames(self) -> usize {
        match self {
            Self::SmallQ8 => MAX_FRAMES,
            Self::LargeV3TurboQ8 => 9_600_000,
            Self::TurboWordPoints => 320_000,
        }
    }

    pub const fn max_source_span_millis(self) -> i64 {
        match self {
            Self::SmallQ8 => 60_000,
            Self::LargeV3TurboQ8 => 600_000,
            Self::TurboWordPoints => 20_000,
        }
    }

    pub const fn request_limit(self) -> RequestLimit {
        match self {
            Self::SmallQ8 | Self::TurboWordPoints => RequestLimit::Standard60,
            Self::LargeV3TurboQ8 => RequestLimit::Extended600,
        }
    }

    pub const fn job_limit(self) -> Duration {
        match self {
            Self::SmallQ8 => JOB_LIMIT,
            Self::LargeV3TurboQ8 => Duration::from_secs(1800),
            Self::TurboWordPoints => Duration::from_secs(300),
        }
    }

    /// Fixed adjacent basename only; never a picker or PATH resolution.
    pub const fn helper_filename(self) -> &'static str {
        #[cfg(windows)]
        match self {
            Self::SmallQ8 => "ct-speech.exe",
            Self::LargeV3TurboQ8 => "ct-speech-turbo.exe",
            Self::TurboWordPoints => "ct-speech-words.exe",
        }
        #[cfg(not(windows))]
        match self {
            Self::SmallQ8 => "ct-speech",
            Self::LargeV3TurboQ8 => "ct-speech-turbo",
            Self::TurboWordPoints => "ct-speech-words",
        }
    }

    pub const fn helper_sha256(self) -> Option<&'static str> {
        match self {
            Self::SmallQ8 => release_identity::HELPER_SHA256,
            Self::LargeV3TurboQ8 => release_identity::turbo::HELPER_SHA256,
            Self::TurboWordPoints => word_release_identity::HELPER_SHA256,
        }
    }

    pub const fn helper_bytes(self) -> Option<u64> {
        match self {
            Self::SmallQ8 => release_identity::HELPER_BYTES,
            Self::LargeV3TurboQ8 => release_identity::turbo::HELPER_BYTES,
            Self::TurboWordPoints => word_release_identity::HELPER_BYTES,
        }
    }

    pub const fn build_id(self) -> &'static str {
        match self {
            Self::SmallQ8 => release_identity::BUILD_ID,
            Self::LargeV3TurboQ8 => release_identity::turbo::BUILD_ID,
            Self::TurboWordPoints => word_release_identity::BUILD_ID,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription_review::backend::RuntimeConfig;

    #[test]
    fn explicit_profile_does_not_guess_from_same_existing_paths_or_change_default() {
        let directory = tempfile::tempdir().unwrap();
        let model = directory.path().join("ambiguous-selected-model");
        let vad = directory.path().join("common-vad");
        std::fs::write(&model, b"configuration only; not verified native bytes").unwrap();
        std::fs::write(&vad, b"configuration only").unwrap();
        let small = RuntimeConfig::installed(model.clone(), vad.clone()).unwrap();
        let large =
            RuntimeConfig::installed_profile(ModelProfile::LargeV3TurboQ8, model, vad).unwrap();
        assert_eq!(ModelProfile::default(), ModelProfile::SmallQ8);
        assert_eq!(small.profile(), ModelProfile::SmallQ8);
        assert_eq!(large.profile(), ModelProfile::LargeV3TurboQ8);
        assert_eq!(small.model_path(), large.model_path());
        assert_eq!(small.vad_path(), large.vad_path());
        assert_ne!(small, large, "profile is part of configuration authority");
        assert_ne!(small.profile().build_id(), large.profile().build_id());
        assert_ne!(
            small.profile().helper_filename(),
            large.profile().helper_filename()
        );
        assert_eq!(small.profile().job_limit(), Duration::from_secs(600));
        assert_eq!(large.profile().job_limit(), Duration::from_secs(1800));
        for profile in [ModelProfile::SmallQ8, ModelProfile::LargeV3TurboQ8] {
            assert_eq!(
                profile.max_frames() as u64,
                profile.request_limit().frames()
            );
            assert_eq!(
                profile.max_source_span_millis() as u64 * 16,
                profile.request_limit().frames()
            );
        }
    }
}
