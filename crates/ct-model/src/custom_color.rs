//! Self-contained custom color declarations. Shader admission is a renderer concern;
//! persistence validates package data and picture scope without a running GPU device.
use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub const MAX_PACKAGE_BYTES: usize = 16 * 1024;
pub const MAX_EXPRESSION_BYTES: usize = 2048;
pub const MAX_PARAMETERS: usize = 4;
pub const PACKAGE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomColorProfile {
    #[serde(rename = "clip-color-v1")]
    ClipColorV1,
    /// Opt-in recorded source-space cursor; older readers reject this profile.
    #[serde(rename = "clip-color-cursor-v1")]
    ClipColorCursorV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomColorCapability {
    #[serde(rename = "clip-color")]
    ClipColor,
    #[serde(rename = "visible-uv")]
    VisibleUv,
    #[serde(rename = "clip-progress")]
    ClipProgress,
    #[serde(rename = "recorded-cursor")]
    RecordedCursor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "ParameterWire")]
pub struct CustomColorParameter {
    /// Case-sensitive stable ASCII identity; declaration order owns the uniform slot.
    pub id: String,
    pub label: String,
    pub min: f32,
    pub default: f32,
    pub max: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "PackageWire")]
pub struct CustomColorPackage {
    pub version: u32,
    pub profile: CustomColorProfile,
    pub name: String,
    pub author: String,
    /// Preserved declaration, not a verified grant of redistribution rights.
    pub license: String,
    pub expression: Arc<str>,
    pub parameters: Vec<CustomColorParameter>,
    pub required_capabilities: Vec<CustomColorCapability>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "EffectWire")]
pub struct CustomColorEffect {
    pub package: CustomColorPackage,
    /// Exactly one value per declaration, in declaration order.
    pub values: Vec<f32>,
    pub enabled: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum CustomColorError {
    #[error("invalid custom color {0}")]
    Invalid(&'static str),
    #[error("invalid custom color JSON: {0}")]
    Json(#[from] serde_json::Error),
}

type Result<T> = std::result::Result<T, CustomColorError>;

fn text(value: &str, limit: usize, multiline: bool) -> bool {
    !value.trim().is_empty()
        && value.len() <= limit
        && !value
            .chars()
            .any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\r' | '\t')))
}

fn number(value: f32) -> bool {
    value.is_finite() && (-2.0..=2.0).contains(&value)
}

impl CustomColorParameter {
    pub fn validate(&self) -> Result<()> {
        let mut id = self.id.bytes();
        if self.id.len() > 32
            || !id
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
            || !id.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            || !text(&self.label, 128, false)
        {
            return Err(CustomColorError::Invalid("parameter identity or label"));
        }
        if ![self.min, self.default, self.max].into_iter().all(number)
            || self.min > self.default
            || self.default > self.max
        {
            return Err(CustomColorError::Invalid("parameter range"));
        }
        Ok(())
    }
}

impl CustomColorPackage {
    /// Limits the complete standalone JSON before parsing, including whitespace.
    /// Project deserialization also validates each payload but retains the existing
    /// project's overall loading/allocation contract.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_PACKAGE_BYTES {
            return Err(CustomColorError::Invalid("package byte limit"));
        }
        Ok(serde_json::from_slice(bytes)?)
    }

    pub fn validate(&self) -> Result<()> {
        if self.version != PACKAGE_VERSION {
            return Err(CustomColorError::Invalid("package version"));
        }
        if !text(&self.name, 256, false)
            || !text(&self.author, 256, false)
            || !text(&self.license, 4096, true)
        {
            return Err(CustomColorError::Invalid("metadata"));
        }
        if self.expression.trim().is_empty()
            || self.expression.len() > MAX_EXPRESSION_BYTES
            || !self.expression.is_ascii()
            || self
                .expression
                .bytes()
                .any(|c| c.is_ascii_control() && !matches!(c, b'\n' | b'\r' | b'\t'))
        {
            return Err(CustomColorError::Invalid("expression text"));
        }
        if self.parameters.len() > MAX_PARAMETERS {
            return Err(CustomColorError::Invalid("parameter count"));
        }
        for (index, parameter) in self.parameters.iter().enumerate() {
            parameter.validate()?;
            if self.parameters[..index]
                .iter()
                .any(|p| p.id == parameter.id)
            {
                return Err(CustomColorError::Invalid("duplicate parameter identity"));
            }
        }
        if self.required_capabilities.len() > 4 {
            return Err(CustomColorError::Invalid("required capability count"));
        }
        for (index, capability) in self.required_capabilities.iter().enumerate() {
            if self.required_capabilities[..index].contains(capability) {
                return Err(CustomColorError::Invalid("duplicate required capability"));
            }
        }
        let cursor = self
            .required_capabilities
            .contains(&CustomColorCapability::RecordedCursor);
        if cursor != (self.profile == CustomColorProfile::ClipColorCursorV1) {
            return Err(CustomColorError::Invalid(
                "recorded cursor profile/capability",
            ));
        }
        // Count encoded bytes, including escaping, without cloning shader/metadata.
        if serde_json::to_writer(EncodedSize(0), self).is_err() {
            return Err(CustomColorError::Invalid("encoded package byte limit"));
        }
        Ok(())
    }

    pub fn uses_recorded_cursor(&self) -> bool {
        self.profile == CustomColorProfile::ClipColorCursorV1
    }

    /// Creates the editable default state. Validate before rendering or committing
    /// packages assembled directly through public fields.
    pub fn defaults(&self) -> CustomColorEffect {
        CustomColorEffect {
            package: self.clone(),
            values: self.parameters.iter().map(|p| p.default).collect(),
            enabled: true,
        }
    }
}

struct EncodedSize(usize);
impl std::io::Write for EncodedSize {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_add(bytes.len())
            .filter(|&n| n <= MAX_PACKAGE_BYTES)
            .ok_or_else(|| std::io::Error::other("custom color package byte limit"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl CustomColorEffect {
    pub fn supports(source: &crate::ClipSource) -> bool {
        // Effect-library placeholders use a solid clip. A Group would sample
        // an already composited subscene, outside the clip-color-v1 profile.
        matches!(
            source,
            crate::ClipSource::Media {
                video_stream: Some(_),
                ..
            } | crate::ClipSource::Color(_)
        )
    }

    pub fn validate_for_source(&self, source: &crate::ClipSource) -> Result<()> {
        self.validate()?;
        if self.enabled && !Self::supports(source) {
            return Err(CustomColorError::Invalid("picture source"));
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        self.package.validate()?;
        if self.values.len() != self.package.parameters.len() {
            return Err(CustomColorError::Invalid("applied parameter arity"));
        }
        for (&value, declaration) in self.values.iter().zip(&self.package.parameters) {
            if !number(value) || value < declaration.min || value > declaration.max {
                return Err(CustomColorError::Invalid("applied parameter value"));
            }
        }
        Ok(())
    }

    /// Fixed uniform layout for a validated effect; unused slots are exactly zero.
    /// This method neither validates/compiles WGSL nor clamps invalid model values.
    pub fn shader_parameters(&self) -> [f32; 4] {
        let mut result = [0.0; 4];
        for (slot, &value) in result.iter_mut().zip(&self.values) {
            *slot = value;
        }
        result
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ParameterWire {
    id: String,
    label: String,
    min: f64,
    default: f64,
    max: f64,
}

fn wire_number(value: f64) -> Result<f32> {
    // Reject JSON values outside the contract before f32 rounding can hide them.
    if !value.is_finite() || !(-2.0..=2.0).contains(&value) {
        return Err(CustomColorError::Invalid("numeric bound"));
    }
    Ok(value as f32)
}

impl TryFrom<ParameterWire> for CustomColorParameter {
    type Error = CustomColorError;
    fn try_from(value: ParameterWire) -> Result<Self> {
        if value.min > value.default || value.default > value.max {
            return Err(CustomColorError::Invalid("parameter range"));
        }
        let result = Self {
            id: value.id,
            label: value.label,
            min: wire_number(value.min)?,
            default: wire_number(value.default)?,
            max: wire_number(value.max)?,
        };
        result.validate()?;
        Ok(result)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackageWire {
    version: u32,
    profile: CustomColorProfile,
    name: String,
    author: String,
    license: String,
    expression: Arc<str>,
    parameters: Vec<CustomColorParameter>,
    required_capabilities: Vec<CustomColorCapability>,
}

impl TryFrom<PackageWire> for CustomColorPackage {
    type Error = CustomColorError;
    fn try_from(value: PackageWire) -> Result<Self> {
        let result = Self {
            version: value.version,
            profile: value.profile,
            name: value.name,
            author: value.author,
            license: value.license,
            expression: value.expression,
            parameters: value.parameters,
            required_capabilities: value.required_capabilities,
        };
        result.validate()?;
        Ok(result)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectWire {
    package: CustomColorPackage,
    values: Vec<f64>,
    enabled: bool,
}

impl TryFrom<EffectWire> for CustomColorEffect {
    type Error = CustomColorError;
    fn try_from(value: EffectWire) -> Result<Self> {
        if value.values.len() != value.package.parameters.len() {
            return Err(CustomColorError::Invalid("applied parameter arity"));
        }
        let result = Self {
            package: value.package,
            values: value
                .values
                .into_iter()
                .map(wire_number)
                .collect::<Result<_>>()?,
            enabled: value.enabled,
        };
        result.validate()?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clip, ClipSource, Group, Project, Time, Timeline, VisualEffects};

    const PACKAGE: &str = r#"{
        "version":1,"profile":"clip-color-v1","name":"Invert mix",
        "author":"Generated test fixture","license":"CC0-1.0",
        "expression":"mix(rgb, vec3f(1.0) - rgb, vec3f(p.x))",
        "parameters":[{"id":"strength","label":"Strength","min":0,"default":1,"max":1}],
        "required_capabilities":["clip-color"]
    }"#;

    #[test]
    fn package_and_applied_roundtrip_preserve_source_and_ordered_values() {
        let package = CustomColorPackage::parse(PACKAGE.as_bytes()).unwrap();
        let mut effect = package.defaults();
        assert_eq!(effect.shader_parameters(), [1.0, 0.0, 0.0, 0.0]);
        effect.values[0] = 0.25;
        effect.enabled = false;
        let json = serde_json::to_string(&effect).unwrap();
        let back: CustomColorEffect = serde_json::from_str(&json).unwrap();
        assert_eq!(back, effect);
        assert_eq!(back.shader_parameters(), [0.25, 0.0, 0.0, 0.0]);
        assert!(Arc::ptr_eq(&package.expression, &effect.package.expression));
        assert!(serde_json::from_str::<CustomColorEffect>(&json.replace("0.25", "1.25")).is_err());
        effect.values.push(0.0);
        assert!(effect.validate().is_err());
    }

    #[test]
    fn package_refuses_unknowns_duplicates_bounds_and_nonfinite_direct_values() {
        for invalid in [
            PACKAGE.replace("clip-color-v1", "clip-color-v2"),
            PACKAGE.replace("\"version\":1", "\"version\":2"),
            PACKAGE.replace("[\"clip-color\"]", "[\"clip-color\",\"clip-color\"]"),
            PACKAGE.replace("[\"clip-color\"]", "[\"file-read\"]"),
            PACKAGE.replace("\"max\":1", "\"max\":2.00000001"),
            PACKAGE.replace("\"default\":1", "\"default\":-1"),
            PACKAGE.replace("\"version\":1", "\"extra\":true,\"version\":1"),
        ] {
            assert!(
                CustomColorPackage::parse(invalid.as_bytes()).is_err(),
                "{invalid}"
            );
        }
        assert!(CustomColorPackage::parse(&vec![b' '; MAX_PACKAGE_BYTES + 1]).is_err());
        let mut package = CustomColorPackage::parse(PACKAGE.as_bytes()).unwrap();
        package.parameters.push(package.parameters[0].clone());
        assert!(package.validate().is_err());
        package.parameters.pop();
        package.parameters[0].default = f32::NAN;
        assert!(package.validate().is_err());
        package.parameters[0].default = 1.0;
        package.expression = "x".repeat(MAX_EXPRESSION_BYTES + 1).into();
        assert!(package.validate().is_err());
        package.expression = "\u{03bb}".into();
        assert!(package.validate().is_err());
    }

    #[test]
    fn nested_persistence_uses_version_23_only_when_payload_exists() {
        let ordinary = Project::default().to_json(None).unwrap();
        assert!(!ordinary.contains("custom_color"));
        assert_eq!(
            serde_json::to_string(&VisualEffects::default()).unwrap(),
            "{}"
        );
        let duration = Time::from_millis(1000);
        let mut child = Timeline::with_tracks(1);
        let mut clip = Clip::new(
            Time::ZERO,
            duration,
            ClipSource::Color([255; 4]),
            Time::ZERO,
            None,
        );
        let mut effect = CustomColorPackage::parse(PACKAGE.as_bytes())
            .unwrap()
            .defaults();
        effect.enabled = false;
        clip.effects.custom_color = Some(effect.clone());
        child.insert_clip(0, clip).unwrap();
        let mut project = Project::default();
        let group = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    duration,
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(duration),
                ),
            )
            .unwrap();
        assert_eq!(project.required_version(), 23);
        let json = project.to_json(None).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&json).unwrap()["version"],
            23
        );
        let loaded = Project::from_json(&json, None).unwrap();
        assert!(
            loaded
                .timeline
                .clips_recursive()
                .iter()
                .any(|c| c.effects.custom_color.as_ref() == Some(&effect))
        );
        let mut invalid: serde_json::Value = serde_json::from_str(&json).unwrap();
        invalid["timeline"]["tracks"][0]["clips"][0]["source"]["Group"]["timeline"]["tracks"][0]
            ["clips"][0]["effects"]["custom_color"]["values"] = serde_json::json!([1.5]);
        assert!(Project::from_json(&invalid.to_string(), None).is_err());
        // Public mutable fields are checked on saving and direct timeline validation too.
        project.timeline.for_each_clip_mut(|c| {
            if let Some(effect) = &mut c.effects.custom_color {
                effect.values[0] = f32::INFINITY;
            }
        });
        assert!(project.to_json(None).is_err());
        assert!(project.timeline.validate().is_err());
        project.timeline.delete_clips(&[group]).unwrap();
        assert_eq!(
            project.required_version(),
            Project::default().required_version()
        );
        assert!(!project.to_json(None).unwrap().contains("custom_color"));
    }

    #[test]
    fn recorded_cursor_profile_is_explicit_and_uses_existing_payload_schema() {
        let cursor = PACKAGE
            .replace("clip-color-v1", "clip-color-cursor-v1")
            .replace("[\"clip-color\"]", "[\"clip-color\",\"recorded-cursor\"]")
            .replace(
                "mix(rgb, vec3f(1.0) - rgb, vec3f(p.x))",
                "vec3f(cursor, cursor_available)",
            );
        let package = CustomColorPackage::parse(cursor.as_bytes()).unwrap();
        assert!(package.uses_recorded_cursor());
        assert!(
            !CustomColorPackage::parse(PACKAGE.as_bytes())
                .unwrap()
                .uses_recorded_cursor()
        );
        assert!(
            CustomColorPackage::parse(
                cursor
                    .replace("clip-color-cursor-v1", "clip-color-v1")
                    .as_bytes()
            )
            .is_err()
        );
        assert!(
            CustomColorPackage::parse(cursor.replace(",\"recorded-cursor\"", "").as_bytes())
                .is_err()
        );
        let mut project = Project::default();
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(1000),
            ClipSource::Color([255; 4]),
            Time::ZERO,
            None,
        );
        clip.effects.custom_color = Some(package.defaults());
        project.timeline.insert_clip(0, clip).unwrap();
        assert_eq!(project.required_version(), 23);
        let json = project.to_json(None).unwrap();
        assert_eq!(
            Project::from_json(&json, None).unwrap().timeline,
            project.timeline
        );
        assert!(json.contains("clip-color-cursor-v1"));
    }
}
