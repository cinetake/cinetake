//! Host-selected fixed export delivery; clients cannot select arbitrary options.
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportGrantProfile {
    SoftwareMp4,
    SoftwareHevc,
    SoftwareAv1,
    SoftwareProres,
    SoftwareMkv,
    SoftwareWebm,
    OfflineHtml,
    Scorm12Preview,
    FramePng,
    AudioWav,
    AudioM4a,
    AudioMp3,
    AudioFlac,
    AnimatedGif,
}

impl<'de> Deserialize<'de> for ExportGrantProfile {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Profile;
        impl<'de> de::Visitor<'de> for Profile {
            type Value = ExportGrantProfile;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(
                    "software_mp4, software_hevc, software_av1, software_prores, software_mkv, software_webm, offline_html, scorm12_preview, frame_png, audio_wav, audio_flac, animated_gif, audio_m4a or audio_mp3 as a string",
                )
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "software_mp4" => Ok(ExportGrantProfile::SoftwareMp4),
                    "software_hevc" => Ok(ExportGrantProfile::SoftwareHevc),
                    "software_av1" => Ok(ExportGrantProfile::SoftwareAv1),
                    "software_prores" => Ok(ExportGrantProfile::SoftwareProres),
                    "software_mkv" => Ok(ExportGrantProfile::SoftwareMkv),
                    "software_webm" => Ok(ExportGrantProfile::SoftwareWebm),
                    "offline_html" => Ok(ExportGrantProfile::OfflineHtml),
                    "scorm12_preview" => Ok(ExportGrantProfile::Scorm12Preview),
                    "frame_png" => Ok(ExportGrantProfile::FramePng),
                    "audio_wav" => Ok(ExportGrantProfile::AudioWav),
                    "audio_m4a" => Ok(ExportGrantProfile::AudioM4a),
                    "audio_mp3" => Ok(ExportGrantProfile::AudioMp3),
                    "audio_flac" => Ok(ExportGrantProfile::AudioFlac),
                    "animated_gif" => Ok(ExportGrantProfile::AnimatedGif),
                    _ => Err(E::unknown_variant(
                        value,
                        &[
                            "software_mp4",
                            "software_hevc",
                            "software_av1",
                            "software_prores",
                            "software_mkv",
                            "software_webm",
                            "offline_html",
                            "scorm12_preview",
                            "frame_png",
                            "audio_wav",
                            "audio_m4a",
                            "audio_mp3",
                            "audio_flac",
                            "animated_gif",
                        ],
                    )),
                }
            }
        }
        deserializer.deserialize_str(Profile)
    }
}

#[cfg(test)]
#[path = "export_grant/frame_png.rs"]
mod frame_png;
