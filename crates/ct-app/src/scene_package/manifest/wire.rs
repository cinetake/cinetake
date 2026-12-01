use super::*;
use serde_json::{Value, json};
use std::io::Write;

pub(super) fn encode(
    s: &RecordingSpec,
    video: FileIdentity,
    license: Option<FileIdentity>,
) -> io::Result<Vec<u8>> {
    let mut files = vec![entry(MEDIA_PATH, video)];
    if let Some(file) = license {
        files.push(entry(LICENSE_PATH, file));
    }
    let mut rights = json!({
        "redistributable": s.rights.redistributable,
        "license": &s.rights.license,
        "source": &s.rights.source,
    });
    if let Some(a) = &s.rights.attribution {
        rights["attribution"] = json!(a);
    }
    if s.rights.license_attached {
        rights["licensePath"] = json!(LICENSE_PATH);
    }
    let mut disclosure = json!({
        "deepfake": s.disclosure.deepfake,
        "platformFlags": {"youtubeGenAi": s.disclosure.youtube_gen_ai},
    });
    if let Some(reviewer) = &s.disclosure.reviewed_by {
        disclosure["reviewedBy"] = json!(reviewer);
    }
    let mut recording = json!({"mediaId":"vid_rec"});
    if let Some(title) = &s.title {
        recording["title"] = json!(title);
    }
    if !s.chapters.is_empty() {
        recording["chapters"] = json!(&s.chapters);
    }
    let mut manifest = json!({
        "format":"scene-package", "version":"1.0", "kind":"recording",
        "id":&s.package_id, "createdAt":&s.created_at,
        "generator":{"name":&s.generator_name,"version":&s.generator_version},
        "requiredFeatures":[], "optionalFeatures":[], "files":files,
        "disclosure":disclosure,
        "media":[{
            "id":"vid_rec", "kind":"video", "path":MEDIA_PATH,
            "width":s.media.width, "height":s.media.height, "duration":s.media.duration,
            "frameRate":s.media.frame_rate, "audioStreams":&s.media.audio_streams,
            "provenance":&s.provenance, "rights":rights,
        }],
        "recording":recording,
    });
    if let Some(language) = &s.language {
        manifest["language"] = json!(language);
    }
    let mut target = BoundedJson(Vec::new());
    serde_json::to_writer(&mut target, &manifest).map_err(io::Error::other)?;
    Ok(target.0)
}

fn entry(path: &str, file: FileIdentity) -> Value {
    let mut hash = String::with_capacity(64);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for b in file.sha256 {
        hash.push(HEX[(b >> 4) as usize] as char);
        hash.push(HEX[(b & 15) as usize] as char);
    }
    json!({"path":path,"bytes":file.bytes,"sha256":hash})
}

struct BoundedJson(Vec<u8>);
impl Write for BoundedJson {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_MANIFEST_BYTES.saturating_sub(self.0.len()) {
            return Err(invalid("encoded manifest size"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
