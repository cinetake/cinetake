use super::*;
use manifest::{Disclosure, RecordingSpec};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
};

pub(super) fn prepare(spec: Spec, takes: Vec<Take>) -> io::Result<Prepared> {
    if !(1..=MAX_TAKES).contains(&takes.len()) {
        return Err(invalid("takes writer requires 1..256 kept takes"));
    }
    if !id(&spec.based_on.package_id)
        || !id(&spec.based_on.project_ref)
        || !revision(&spec.based_on.revision)
    {
        return Err(invalid("exact shotlist basedOn identity/revision required"));
    }
    let mut ids = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    let mut preferred = BTreeSet::new();
    let mut licenses = Vec::<License>::new();
    let mut license_hashes = BTreeMap::<[u8; 32], usize>::new();
    let mut license_bytes = 0usize;
    let mut artifacts = Vec::with_capacity(takes.len());
    let mut summaries = Vec::with_capacity(takes.len());
    let mut media = Vec::with_capacity(takes.len());
    let mut assignments = Vec::with_capacity(takes.len());
    let mut files = Vec::new();
    // The three arrays are installed after their members have been counted.
    let mut budget = Budget {
        values: 3,
        text: 15,
    };
    let mut payload_bytes = 0u64;
    for (index, mut take) in takes.into_iter().enumerate() {
        let a = &take.assignment;
        if !id(&a.id)
            || !id(&a.shot_id)
            || !revision(&a.shot_revision)
            || !(1..=manifest::MAX_SAFE).contains(&a.number)
            || !(1..=manifest::MAX_SAFE).contains(&a.version)
            || !ids.insert(a.id.clone())
            || !numbers.insert((a.shot_id.clone(), a.number))
            || (a.preferred && !preferred.insert(a.shot_id.clone()))
        {
            return Err(invalid(
                "take identity, assignment, number, version or preferred conflict",
            ));
        }
        let metadata = take.artifact.metadata().clone();
        // The actual B1 producer exposes one rendered H264/AAC medium, not a
        // webcam or transcript. Keep its own audited formats, including old ones.
        if metadata.audio_streams.len() != 1 {
            return Err(invalid("basic take requires the audited B1 audio stream"));
        }
        let identity = FileIdentity {
            bytes: take.artifact.bytes(),
            sha256: take.artifact.sha256(),
        };
        let observation = stream::Observation::capture(&mut take.artifact, identity)?;
        let attachment = if let Some(bytes) = take.license.take() {
            if bytes.is_empty() || bytes.len() > MAX_LICENSE || std::str::from_utf8(&bytes).is_err()
            {
                return Err(invalid(
                    "declared licence must contain 1..1048576 literal UTF8 bytes",
                ));
            }
            let identity = FileIdentity {
                bytes: bytes.len() as u64,
                sha256: Sha256::digest(&bytes).into(),
            };
            let slot = if let Some(&slot) = license_hashes.get(&identity.sha256) {
                if licenses[slot].bytes != bytes {
                    return Err(invalid("licence digest collision"));
                }
                slot
            } else {
                license_bytes = license_bytes
                    .checked_add(bytes.len())
                    .filter(|n| *n <= MAX_LICENSES)
                    .ok_or_else(|| invalid("combined licence text limit"))?;
                let slot = licenses.len();
                let path = format!("licenses/license-{slot:04}.txt");
                license_hashes.insert(identity.sha256, slot);
                licenses.push(License {
                    path,
                    bytes,
                    identity,
                });
                slot
            };
            Some(slot)
        } else {
            None
        };
        if take.rights.license_attached != attachment.is_some() {
            return Err(invalid("take licence declaration/attachment mismatch"));
        }
        let mut validation = RecordingSpec {
            package_id: spec.package_id.clone(),
            created_at: spec.created_at.clone(),
            generator_name: spec.generator_name.clone(),
            generator_version: spec.generator_version.clone(),
            language: spec.language.clone(),
            title: None,
            range_duration: metadata.duration,
            media: metadata.clone(),
            chapters: vec![],
            rights: take.rights,
            provenance: take.provenance,
            disclosure: Disclosure::default(),
        };
        // Reuse the B1 contract rather than constructing a second rights or
        // provenance validator. Project only its validated media object below.
        let b1 = validation.to_json(identity, attachment.map(|i| licenses[i].identity))?;
        validation.created_at = a.recorded_at.clone();
        validation.validate()?; // Original recordedAt gets the same strict calendar check.
        let mut serialized: Value = serde_json::from_slice(&b1).map_err(io::Error::other)?;
        let mut medium = serialized["media"][0].take();
        let media_id = format!("take_media_{index:04}");
        let media_path = format!("takes/take-{index:04}.mp4");
        let license_path = attachment.map(|i| licenses[i].path.clone());
        medium["id"] = json!(&media_id);
        medium["path"] = json!(&media_path);
        if let Some(path) = &license_path {
            medium["rights"]["licensePath"] = json!(path);
        }
        let digest = content_hash(identity.sha256);
        let assignment = json!({
            "id": &a.id, "version": a.version, "contentHash": hex(digest),
            "shotId": &a.shot_id, "shotRevision": &a.shot_revision, "take": a.number,
            "mediaId": &media_id, "preferred": a.preferred, "recordedAt": &a.recorded_at,
        });
        budget.add(&medium)?;
        budget.add(&assignment)?;
        let file = entry(&media_path, identity);
        budget.add(&file)?;
        files.push(file);
        media.push(medium);
        assignments.push(assignment);
        payload_bytes = payload_bytes
            .checked_add(identity.bytes)
            .filter(|n| *n <= MAX_PAYLOAD)
            .ok_or_else(|| invalid("takes package payload limit"))?;
        summaries.push(Summary {
            assignment: take.assignment,
            metadata,
            media: identity,
            content_hash: digest,
            media_id,
            media_path,
            license_path,
        });
        artifacts.push(Retained {
            artifact: take.artifact,
            observation,
        });
    }
    for license in &licenses {
        let file = entry(&license.path, license.identity);
        budget.add(&file)?;
        files.push(file);
    }
    let mut root = json!({
        "format":"scene-package", "version":"1.0", "kind":"takes", "id":spec.package_id,
        "createdAt":spec.created_at, "generator":{"name":spec.generator_name,"version":spec.generator_version},
        "requiredFeatures":[], "optionalFeatures":[],
        "basedOn":{"packageId":spec.based_on.package_id,"projectRef":spec.based_on.project_ref,"revision":spec.based_on.revision},
    });
    if let Some(language) = spec.language {
        root["language"] = json!(language);
    }
    budget.add(&root)?;
    root["files"] = Value::Array(files);
    root["media"] = Value::Array(media);
    root["takes"] = Value::Array(assignments);
    let mut encoded = JsonWriter(Vec::new());
    serde_json::to_writer(&mut encoded, &root).map_err(io::Error::other)?;
    if u128::from(payload_bytes) + license_bytes as u128 + encoded.0.len() as u128
        > u128::from(MAX_PAYLOAD)
    {
        return Err(invalid("complete takes package exceeds 20 GiB"));
    }
    Ok(Prepared {
        manifest: encoded.0,
        summaries,
        artifacts,
        licenses,
    })
}

fn id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn revision(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
}
fn entry(path: &str, file: FileIdentity) -> Value {
    json!({"path":path,"bytes":file.bytes,"sha256":hex(file.sha256)})
}

struct Budget {
    values: usize,
    text: usize,
}
impl Budget {
    fn add(&mut self, value: &Value) -> io::Result<()> {
        self.values += 1;
        if self.values > 1_000_000 {
            return Err(invalid("aggregate manifest value limit"));
        }
        match value {
            Value::String(text) => {
                self.text += text.len();
                if text.len() > 65_536 || self.text > manifest::MAX_MANIFEST_BYTES {
                    return Err(invalid("aggregate manifest text limit"));
                }
            }
            Value::Array(values) => {
                for v in values {
                    self.add(v)?;
                }
            }
            Value::Object(values) => {
                for (key, v) in values {
                    self.text += key.len();
                    self.add(v)?;
                }
            }
            _ => {}
        }
        if self.text > manifest::MAX_MANIFEST_BYTES {
            return Err(invalid("aggregate manifest text limit"));
        }
        Ok(())
    }
}
struct JsonWriter(Vec<u8>);
impl Write for JsonWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > manifest::MAX_MANIFEST_BYTES.saturating_sub(self.0.len()) {
            return Err(invalid("encoded takes manifest exceeds 16 MiB"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
