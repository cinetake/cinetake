use super::MAX_SVG_SHAPES;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgOpacityGroup {
    pub first_shape: usize,
    pub end_shape: usize,
    /// Normalized opacity, not the percentage used by Lottie group state.
    pub opacity: f64,
}

pub(super) fn deserialize_groups<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Vec<SvgOpacityGroup>, D::Error> {
    struct Groups;
    impl<'de> serde::de::Visitor<'de> for Groups {
        type Value = Vec<SvgOpacityGroup>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("at most 512 SVG opacity ranges")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            use serde::de::Error;
            if seq.size_hint().is_some_and(|n| n > MAX_SVG_SHAPES) {
                return Err(A::Error::custom("SVG opacity range count"));
            }
            let mut groups = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(MAX_SVG_SHAPES));
            while groups.len() < MAX_SVG_SHAPES {
                match seq.next_element::<SvgOpacityGroup>()? {
                    Some(group) => groups.push(group),
                    None => return Ok(groups),
                }
            }
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("SVG opacity range count"));
            }
            Ok(groups)
        }
    }
    de.deserialize_seq(Groups)
}
