//! A single SCO package; its optional LMS adapter does not change the project.
use super::{scorm_controls::Controls, *};
use ct_i18n::Translator;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    ops::Range,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

pub(super) const MAX_ZIP_BYTES: u64 = u32::MAX as u64 - 1;
pub(super) const PLACEHOLDER: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";
pub(super) const ASSETS: [(&str, &str); 6] = [
    ("player.css", archive::CSS),
    ("player.js", archive::SCRIPT),
    ("training.css", include_str!("training.css")),
    ("training.js", include_str!("training.js")),
    ("scorm12.js", include_str!("scorm12.js")),
    ("scorm-bootstrap.js", include_str!("scorm-bootstrap.js")),
];

pub(super) struct Document {
    pub manifest: String,
    pub fingerprint: Range<usize>,
    pub video_sha256: Option<[u8; 32]>,
    /// Root control files written after the manifest, when installed.
    pub controls: Option<Arc<Controls>>,
}

pub(super) fn validate_title(title: &str) -> Result<()> {
    if title.chars().all(|ch| {
        matches!(ch, '\u{9}' | '\u{a}' | '\u{d}' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
    }) {
        Ok(())
    } else {
        Err(HtmlError::ScormTitle)
    }
}

pub(super) fn append(html: &mut String, job: &HtmlJob, tr: &Translator) -> Result<Document> {
    use document::{append, escape};
    validate_title(&job.title)?;
    append(
        html,
        "<section id=\"scorm-panel\" aria-labelledby=\"scorm-heading\" data-fingerprint=\"",
    )?;
    let start = html.len();
    append(html, PLACEHOLDER)?;
    let fingerprint = start..html.len();
    append(
        html,
        &format!(
            "\" data-range-start-ticks=\"{}\" data-range-end-ticks=\"{}\"><h2 id=\"scorm-heading\">",
            job.video.range.0.ticks(),
            job.video.range.1.ticks()
        ),
    )?;
    escape(html, &tr.format("html-scorm-title", None))?;
    append(html, "</h2><p>")?;
    escape(html, &tr.format("html-scorm-help", None))?;
    append(
        html,
        "</p><p id=\"scorm-status\" role=\"status\" aria-live=\"polite\"></p><pre id=\"scorm-error\" hidden></pre>",
    )?;
    for name in ["retry", "exit", "practice", "replace"] {
        append(
            html,
            &format!("<button type=\"button\" id=\"scorm-{name}\" hidden>"),
        )?;
        escape(html, &tr.format(&format!("html-scorm-{name}"), None))?;
        append(html, "</button> ")?;
    }
    append(html, "<div hidden>")?;
    for reason in [
        "saved",
        "save-failed",
        "finished",
        "finish-unsaved",
        "finish-failed",
        "practice-unsaved",
        "untracked-practice",
        "relaunch-required",
        "resume-conflict",
        "api-unavailable",
        "initialize-failed",
        "read-only-mode",
        "video-metadata",
        "read-failed",
        "restart",
    ] {
        append(html, &format!("<span data-scorm-label=\"{reason}\">"))?;
        escape(html, &tr.format(&format!("html-scorm-{reason}"), None))?;
        append(html, "</span>")?;
    }
    append(html, "</div></section>")?;
    Ok(Document {
        manifest: manifest(&job.title, job.scorm_controls.is_some())?,
        fingerprint,
        video_sha256: None,
        controls: job.scorm_controls.clone(),
    })
}

/// `with_controls` declares the two root schemas as local package members. The
/// declaration is written only when the files themselves are packaged.
fn manifest(title: &str, with_controls: bool) -> Result<String> {
    use document::{append, escape};
    use scorm_controls::{ADL_NAME, ADL_NAMESPACE, CP_NAME, CP_NAMESPACE};
    let mut out = String::new();
    append(
        &mut out,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest identifier=\"CT_MANIFEST\" version=\"1\" xmlns=\"http://www.imsproject.org/xsd/imscp_rootv1p1p2\" xmlns:adlcp=\"http://www.adlnet.org/xsd/adlcp_rootv1p2\"",
    )?;
    if with_controls {
        append(
            &mut out,
            &format!(
                " xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:schemaLocation=\"{CP_NAMESPACE} {CP_NAME} {ADL_NAMESPACE} {ADL_NAME}\""
            ),
        )?;
    }
    append(
        &mut out,
        "><metadata><schema>ADL SCORM</schema><schemaversion>1.2</schemaversion></metadata><organizations default=\"CT_ORG\"><organization identifier=\"CT_ORG\" structure=\"hierarchical\"><title>",
    )?;
    escape(&mut out, title)?;
    append(
        &mut out,
        "</title><item identifier=\"CT_ITEM\" identifierref=\"CT_SCO\" isvisible=\"true\"><title>",
    )?;
    escape(&mut out, title)?;
    append(
        &mut out,
        "</title></item></organization></organizations><resources><resource identifier=\"CT_SCO\" type=\"webcontent\" adlcp:scormtype=\"sco\" href=\"index.html\"><file href=\"index.html\"/>",
    )?;
    for (name, _) in ASSETS {
        append(&mut out, &format!("<file href=\"{name}\"/>"))?;
    }
    append(
        &mut out,
        "<file href=\"video.mp4\"/></resource></resources></manifest>\n",
    )?;
    Ok(out)
}

fn part(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

pub(super) fn identity(video_sha256: [u8; 32], html: &str) -> String {
    let mut hasher = Sha256::new();
    part(&mut hasher, b"ct-html SCORM 1.2 export fingerprint v1");
    part(&mut hasher, &video_sha256);
    part(&mut hasher, html.as_bytes());
    format!("{:x}", hasher.finalize())
}

pub(super) fn finalize(
    documents: &mut document::Documents,
    video: &Path,
    cancel: &AtomicBool,
) -> Result<()> {
    let Some(scorm) = documents.scorm.as_ref() else {
        return Ok(());
    };
    if scorm.video_sha256.is_some()
        || documents.html.get(scorm.fingerprint.clone()) != Some(PLACEHOLDER)
    {
        return Err(io::Error::from(io::ErrorKind::InvalidData).into());
    }
    publish::check_cancel(cancel)?;
    let mut file = File::open(video)?;
    let expected = file.metadata()?.len();
    check_sizes(documents, expected)?;
    let mut hasher = Sha256::new();
    let mut bytes = 0u64;
    let mut buffer = vec![0; archive::BUFFER_BYTES];
    loop {
        publish::check_cancel(cancel)?;
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        bytes = bytes
            .checked_add(count as u64)
            .ok_or(HtmlError::ScormSize)?;
        if bytes > expected {
            return Err(io::Error::from(io::ErrorKind::InvalidData).into());
        }
        hasher.update(&buffer[..count]);
    }
    if bytes != expected {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
    }
    publish::check_cancel(cancel)?;
    let digest: [u8; 32] = hasher.finalize().into();
    let fingerprint = identity(digest, &documents.html);
    let scorm = documents.scorm.as_mut().unwrap();
    // Only the byte range recorded during generated markup creation is replaced.
    documents
        .html
        .replace_range(scorm.fingerprint.clone(), &fingerprint);
    scorm.video_sha256 = Some(digest);
    Ok(())
}

pub(super) fn check_sizes(documents: &document::Documents, video_bytes: u64) -> Result<()> {
    let scorm = documents
        .scorm
        .as_ref()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    let entries = std::iter::once(("imsmanifest.xml", scorm.manifest.len() as u64))
        .chain(
            scorm
                .controls
                .iter()
                .flat_map(|controls| controls.entries())
                .map(|(name, bytes)| (name, bytes.len() as u64)),
        )
        .chain(std::iter::once(("index.html", documents.html.len() as u64)))
        .chain(
            ASSETS
                .into_iter()
                .map(|(name, text)| (name, text.len() as u64)),
        )
        .chain(std::iter::once(("video.mp4", video_bytes)));
    zip32_size(entries)?;
    Ok(())
}

/// Stored entries, fixed ASCII names, no comments/extras or data descriptors.
/// Actual writes and seeks are bounded too, including central-directory output.
pub(super) fn zip32_size<'a>(entries: impl IntoIterator<Item = (&'a str, u64)>) -> Result<u64> {
    let mut total = 22u64;
    let mut count = 0u32;
    for (name, size) in entries {
        count = count.checked_add(1).ok_or(HtmlError::ScormSize)?;
        if count >= u16::MAX as u32 || size >= u32::MAX as u64 || name.len() >= u16::MAX as usize {
            return Err(HtmlError::ScormSize);
        }
        total = total
            .checked_add(size)
            .and_then(|n| n.checked_add(76 + 2 * name.len() as u64))
            .ok_or(HtmlError::ScormSize)?;
        if total > MAX_ZIP_BYTES {
            return Err(HtmlError::ScormSize);
        }
    }
    Ok(total)
}
