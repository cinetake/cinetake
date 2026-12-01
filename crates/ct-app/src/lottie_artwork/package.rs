//! A deliberately narrow dotLottie2 import profile, not a general ZIP extractor.
//! The official manifest table/example defines initial.animation; its published
//! JSON Schema omits that field. We implement the table, not schema conformance.
//! https://www.dotlottie.io/spec/2.0/
use std::{collections::BTreeSet, fs::File, io::Read, path::Path};

use serde::de::{IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

mod archive;

const MAX_ARCHIVE: usize = 8 * 1024 * 1024;
const MAX_MANIFEST: usize = 16 * 1024;
const MAX_ANIMATION: usize = 2 * 1024 * 1024;
const MAX_ID: usize = 64;

type Result<T> = std::result::Result<T, String>;

fn unsupported(details: impl std::fmt::Display) -> String {
    format!("Unsupported .lottie profile: {details}")
}
fn invalid(details: impl std::fmt::Display) -> String {
    format!("Invalid .lottie archive: {details}")
}

pub(super) fn read_file(path: &Path) -> Result<(String, Vec<u8>)> {
    let io_error = |error: std::io::Error| {
        ct_i18n::tr!("lottie-import-read-error", details = error.to_string())
    };
    let profile_error = |details: String| ct_i18n::tr!("lottie-import-invalid", details = details);
    let mut file = File::open(path).map_err(io_error)?;
    let metadata = file.metadata().map_err(io_error)?;
    if !metadata.is_file() || metadata.len() > MAX_ARCHIVE as u64 {
        return Err(profile_error(unsupported(
            "input must be a regular archive of at most 8 MiB",
        )));
    }
    // Actual input is bounded too, including growth after the metadata check.
    let mut bytes = vec![0; MAX_ARCHIVE + 1];
    let mut used = 0;
    while used < bytes.len() {
        match file.read(&mut bytes[used..]) {
            Ok(0) => break,
            Ok(count) => used += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(io_error(error)),
        }
    }
    if used > MAX_ARCHIVE {
        return Err(profile_error(unsupported("archive exceeds 8 MiB")));
    }
    bytes.truncate(used);
    let animation = parse(&bytes).map_err(profile_error)?;
    let mut name = String::new();
    for ch in path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(|ch| !ch.is_control())
    {
        if name.len() + ch.len_utf8() > ct_model::svg::MAX_SVG_NAME {
            break;
        }
        name.push(ch);
    }
    if name.trim().is_empty() {
        name = ct_i18n::tr("lottie-artwork");
    }
    Ok((name, animation))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: String,
    #[serde(default, deserialize_with = "present_generator")]
    generator: Option<String>,
    animations: Vec<Animation>,
    #[serde(default, deserialize_with = "present_initial")]
    initial: Option<Initial>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Animation {
    id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Initial {
    animation: String,
}
fn present_generator<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    String::deserialize(deserializer).map(Some)
}
fn present_initial<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Initial>, D::Error> {
    Initial::deserialize(deserializer).map(Some)
}

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn animation_profile(bytes: &[u8]) -> Result<()> {
    struct Root;
    impl<'de> Visitor<'de> for Root {
        type Value = ();

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("one animation object without root metadata or duplicate keys")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<(), A::Error> {
            let mut seen = BTreeSet::new();
            while let Some(key) = map.next_key::<String>()? {
                if key.len() > 64 || seen.len() >= 32 {
                    return Err(serde::de::Error::custom(
                        "animation root keys exceed supported bounds",
                    ));
                }
                if key == "meta" {
                    return Err(serde::de::Error::custom(
                        "animation root meta is outside the normalized geometry-only package profile",
                    ));
                }
                if !seen.insert(key) {
                    return Err(serde::de::Error::custom("duplicate animation root key"));
                }
                map.next_value::<IgnoredAny>()?;
            }
            Ok(())
        }
    }
    // This package-only gate neither edits the JSON nor changes ordinary JSON
    // import. Explicit meta, even empty/null, must not disappear into geometry.
    let mut json = serde_json::Deserializer::from_slice(bytes);
    json.deserialize_map(Root).map_err(unsupported)?;
    json.end().map_err(unsupported)
}

fn parse(bytes: &[u8]) -> Result<Vec<u8>> {
    // This inspects/counts at most three bounded central records before zip's
    // constructor can allocate its entry/name inventory from untrusted headers.
    let entries = archive::preflight(bytes)?;
    let mut archive = zip::ZipArchive::with_config(
        zip::read::Config {
            archive_offset: zip::read::ArchiveOffset::Known(0),
        },
        std::io::Cursor::new(bytes),
    )
    .map_err(invalid)?;
    if archive.len() != entries.len() || archive.has_duplicate_names() || archive.offset() != 0 {
        return Err(invalid("ZIP inventory differs from preflight"));
    }
    let manifest_index = entries
        .iter()
        .position(|entry| entry.name == "manifest.json")
        .ok_or_else(|| invalid("missing root manifest.json"))?;
    let json = archive::read_entry(
        &mut archive,
        bytes,
        &entries[manifest_index],
        manifest_index,
    )?;
    let manifest: Manifest = serde_json::from_slice(&json).map_err(|error| {
        unsupported(format_args!("single-animation v2 manifest fields: {error}"))
    })?;
    if manifest.version != "2"
        || manifest.animations.len() != 1
        || !safe_id(&manifest.animations[0].id)
        || manifest.generator.as_ref().is_some_and(|generator| {
            generator.len() > 256 || generator.chars().any(char::is_control)
        })
    {
        return Err(unsupported(
            "requires version 2, one animation, an ASCII alphanumeric/underscore/hyphen ID of 1..64 bytes and a bounded generator",
        ));
    }
    let id = &manifest.animations[0].id;
    if manifest
        .initial
        .as_ref()
        .is_some_and(|initial| &initial.animation != id)
    {
        return Err(unsupported(
            "initial.animation must name the only animation",
        ));
    }
    let expected = format!("a/{id}.json");
    let animation_index = entries
        .iter()
        .position(|entry| entry.name == expected)
        .ok_or_else(|| invalid("declared animation is missing"))?;
    if entries
        .iter()
        .any(|entry| entry.name != "manifest.json" && entry.name != "a/" && entry.name != expected)
    {
        return Err(unsupported(
            "additional animations, resources or package metadata are not supported",
        ));
    }
    // Read the optional empty directory as well so every admitted entry's CRC/EOF
    // is checked. Nothing is extracted, and no manifest playback state is applied.
    if let Some(index) = entries.iter().position(|entry| entry.name == "a/") {
        archive::read_entry(&mut archive, bytes, &entries[index], index)?;
    }
    let animation = archive::read_entry(
        &mut archive,
        bytes,
        &entries[animation_index],
        animation_index,
    )?;
    animation_profile(&animation)?;
    Ok(animation)
}

#[cfg(test)]
mod tests;
