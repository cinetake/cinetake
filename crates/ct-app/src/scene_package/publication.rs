use super::{archive, controller::Form, manifest::*, prepare::Prepared, store};
use std::{
    io::{self, Seek, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

/// The encoded artifact is authoritative for a generator disclosure, including
/// when the render store supplies a previously audited version. Used by the take
/// writer (B4); the recording writer uses [`recording_provenance`] (B1).
pub(super) fn render_provenance(declaration: Provenance, reasons: &[String]) -> Provenance {
    if reasons.is_empty() {
        return declaration;
    }
    Provenance {
        status: ProvenanceStatus::Synthetic,
        asserted_by: Some(Assertion {
            kind: AssertionKind::Generator,
            name: ct_brand::APP_NAME.to_owned(),
        }),
        reasons: reasons.to_vec(),
        ..Default::default()
    }
}

/// Whether the recording evaluates imported synthetic media. Its provenance then
/// names the person who confirms the outgoing review, so the review asks for them.
pub(super) fn needs_confirmer(ready: &Prepared) -> bool {
    !ready.imported.is_empty() || !ready.presentation.synthetic_reasons.is_empty()
}

/// The provenance of the recording medium (acceptance data B1).
///
/// Without imported synthetic media it is the user's own declaration. With them
/// the recording is synthetic: its reasons are those the encoded file is marked
/// for together with those of the segments, its segments say where in the file
/// the imported media lie, and `assertedBy` is the person who confirms the
/// outgoing review. The writer never asserts as a generator: it did not generate
/// the media. The review shows no declaration of its own in this case, so an
/// earlier one in the form does not count. The segments are left out, and the
/// statement covers the whole recording, whenever they do not account for every
/// reason the file is marked for or do not fit the file: a statement is only ever
/// widened, never narrowed.
pub(super) fn recording_provenance(
    declaration: Provenance,
    confirmer: &str,
    imported: &[ct_model::provenance::Segment],
    encoded: &[String],
    duration: u64,
) -> io::Result<Provenance> {
    if imported.is_empty() && encoded.is_empty() {
        return Ok(declaration);
    }
    let name = confirmer.trim();
    if name.is_empty() {
        return Err(invalid(
            "imported synthetic media need the name of the person who confirms the review",
        ));
    }
    let mut reasons: Vec<String> = encoded.to_vec();
    for segment in imported {
        for reason in &segment.reasons {
            if !reasons.contains(reason) {
                reasons.push(reason.clone());
            }
        }
    }
    reasons.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    reasons.dedup();
    let covered = encoded
        .iter()
        .all(|reason| imported.iter().any(|s| s.reasons.contains(reason)));
    let segments = (covered && !imported.is_empty() && imported.len() <= 100_000)
        .then(|| {
            imported
                .iter()
                .map(|segment| {
                    let start = u64::try_from(segment.start.ticks()).ok()?;
                    let length = u64::try_from(segment.duration.ticks()).ok()?;
                    (length > 0 && start.checked_add(length)? <= duration).then(|| Segment {
                        stream: match segment.stream {
                            ct_model::provenance::Stream::Video => {
                                SegmentStream::Video(VideoStream::Video)
                            }
                            ct_model::provenance::Stream::Audio(n) => SegmentStream::Audio(n),
                        },
                        start,
                        duration: length,
                        reasons: segment.reasons.clone(),
                    })
                })
                .collect::<Option<Vec<_>>>()
        })
        .flatten();
    Ok(Provenance {
        status: ProvenanceStatus::Synthetic,
        reasons,
        asserted_by: Some(Assertion {
            kind: AssertionKind::User,
            name: name.to_owned(),
        }),
        segments,
        segments_complete: None,
    })
}

pub(super) fn spec(
    ready: &Prepared,
    form: &Form,
    package_id: &str,
    created_at: &str,
) -> io::Result<RecordingSpec> {
    let mut provenance = form.provenance.clone();
    provenance.asserted_by = match provenance.status {
        ProvenanceStatus::Unknown => None,
        _ => Some(Assertion {
            kind: AssertionKind::User,
            name: form.assertion_name.trim().to_owned(),
        }),
    };
    provenance.reasons = if provenance.status == ProvenanceStatus::Synthetic {
        vec![form.synthetic_reason.trim().to_owned()]
    } else {
        vec![]
    };
    let media = ready.artifact.metadata().clone();
    let provenance = recording_provenance(
        provenance,
        &form.assertion_name,
        &ready.imported,
        &ready.presentation.synthetic_reasons,
        media.duration,
    )?;
    let mut disclosure = form.disclosure.clone();
    disclosure.reviewed_by = if disclosure.deepfake == ReviewState::Unreviewed
        && disclosure.youtube_gen_ai == ReviewState::Unreviewed
    {
        None
    } else {
        Some(Reviewer {
            name: form.reviewer_name.trim().to_owned(),
            reviewed_at: identity()?.1,
        })
    };
    let mut media = media;
    for audio in &mut media.audio_streams {
        audio.language =
            (!form.language.trim().is_empty()).then(|| form.language.trim().to_owned());
    }
    let result = RecordingSpec {
        package_id: package_id.to_owned(),
        created_at: created_at.to_owned(),
        generator_name: ct_brand::APP_NAME.into(),
        generator_version: ct_brand::APP_VERSION.into(),
        language: (!form.language.trim().is_empty()).then(|| form.language.trim().to_owned()),
        title: (!form.title.trim().is_empty()).then(|| form.title.clone()),
        range_duration: u64::try_from(ready.range_duration().ticks())
            .map_err(|_| invalid("range duration"))?,
        media,
        chapters: ready
            .chapters()
            .iter()
            .enumerate()
            .map(|(i, c)| {
                Ok(Chapter {
                    id: format!("chapter-{}", i + 1),
                    start: c
                        .start
                        .ticks()
                        .try_into()
                        .map_err(|_| invalid("chapter start"))?,
                    title: c.title.clone(),
                })
            })
            .collect::<io::Result<_>>()?,
        rights: form.rights.clone(),
        provenance,
        disclosure,
    };
    result.validate()?;
    if result.rights.license_attached
        && (form.license_text.is_empty() || form.license_text.len() > archive::MAX_LICENSE_BYTES)
    {
        return Err(invalid("licence text must contain 1..1048576 UTF8 bytes"));
    }
    Ok(result)
}

pub(super) fn publish(
    destination: &Path,
    prepared: &mut Prepared,
    spec: &RecordingSpec,
    license: Option<&str>,
    cancel: &AtomicBool,
) -> io::Result<()> {
    if destination
        .extension()
        .and_then(|e| e.to_str())
        .is_none_or(|e| !e.eq_ignore_ascii_case("scenepkg"))
    {
        return Err(invalid("package destination must end in .scenepkg"));
    }
    let _pins = store::pin_destination_parent(destination)?;
    prepared.verify(cancel)?;
    let mut retained_license = license
        .map(|text| {
            if text.is_empty() || text.len() > archive::MAX_LICENSE_BYTES {
                return Err(invalid("licence attachment size"));
            }
            let mut file = tempfile::tempfile()?;
            file.write_all(text.as_bytes())?;
            file.rewind()?;
            Ok(file)
        })
        .transpose()?;
    if cancel.load(Ordering::Acquire) {
        return Err(io::Error::from(io::ErrorKind::Interrupted));
    }
    let expected = FileIdentity {
        bytes: prepared.artifact.bytes(),
        sha256: prepared.artifact.sha256(),
    };
    let receipt = archive::publish(
        destination,
        prepared.artifact_mut().file_mut(),
        expected,
        spec,
        retained_license.as_mut(),
        cancel,
    )?;
    log::info!(
        "Scene Package published: {} archive bytes, {} manifest bytes, {} media bytes, license attached {}",
        receipt.archive_bytes,
        receipt.manifest.len(),
        receipt.video.bytes,
        receipt.license.is_some()
    );
    Ok(())
}

#[cfg(windows)]
pub(super) fn identity() -> io::Result<(String, String)> {
    use windows_sys::Win32::{
        Foundation::SYSTEMTIME,
        Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
        System::SystemInformation::GetSystemTime,
    };
    let mut random = [0u8; 16];
    // SAFETY: initialized output buffer, system RNG provider requested explicitly.
    if unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            random.as_mut_ptr(),
            random.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    } < 0
    {
        return Err(io::Error::other("OS random package identity unavailable"));
    }
    let mut now = SYSTEMTIME::default();
    // SAFETY: valid initialized SDK output structure.
    unsafe {
        GetSystemTime(&mut now);
    }
    let id = random
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let at = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
    );
    Ok((format!("recording-{id}"), at))
}
#[cfg(not(windows))]
pub(super) fn identity() -> io::Result<(String, String)> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows B1 writer",
    ))
}
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod marking_tests {
    use super::*;
    use ct_model::{
        Time,
        provenance::{Segment as Found, Stream},
    };

    fn found(stream: Stream, start: i64, duration: i64, reason: &str) -> Found {
        Found {
            stream,
            start: Time(start),
            duration: Time(duration),
            reasons: vec![reason.into()],
        }
    }

    fn b1() -> Vec<Found> {
        vec![
            found(Stream::Video, 2_399_040_000, 423_360_000, "ai-image"),
            found(Stream::Audio(0), 987_840_000, 1_411_200_000, "ai-voice"),
        ]
    }

    const B1_DURATION: u64 = 2_822_400_000;

    #[test]
    fn an_audited_marking_takes_precedence_over_a_form_declaration() {
        let form = Provenance {
            status: ProvenanceStatus::DeclaredNonSynthetic,
            ..Default::default()
        };
        assert_eq!(render_provenance(form.clone(), &[]), form);
        let reasons = vec!["ai-image".to_owned(), "ai-voice".to_owned()];
        let result = render_provenance(form, &reasons);
        assert_eq!(result.status, ProvenanceStatus::Synthetic);
        assert_eq!(result.asserted_by.unwrap().kind, AssertionKind::Generator);
        assert_eq!(result.reasons, reasons);
    }

    #[test]
    fn without_imported_synthetic_media_the_declaration_stands() {
        let form = Provenance {
            status: ProvenanceStatus::DeclaredNonSynthetic,
            ..Default::default()
        };
        assert_eq!(
            recording_provenance(form.clone(), "", &[], &[], B1_DURATION).unwrap(),
            form
        );
    }

    /// `imported-synthetic-on-4s-medium`: segments per stream, no
    /// `segmentsComplete`, and the confirming author as a user, never the writer
    /// as a generator. A declaration left in the form does not count.
    #[test]
    fn imported_synthetic_media_give_segments_asserted_by_the_confirming_user() {
        let form = Provenance {
            status: ProvenanceStatus::DeclaredNonSynthetic,
            ..Default::default()
        };
        let encoded = vec!["ai-image".to_owned(), "ai-voice".to_owned()];
        let result =
            recording_provenance(form, " Recording author ", &b1(), &encoded, B1_DURATION).unwrap();
        assert_eq!(result.status, ProvenanceStatus::Synthetic);
        assert_eq!(result.reasons, encoded);
        assert_eq!(
            result.asserted_by,
            Some(Assertion {
                kind: AssertionKind::User,
                name: "Recording author".into(),
            })
        );
        assert_eq!(result.segments_complete, None);
        assert_eq!(
            result.segments.unwrap(),
            [
                Segment {
                    stream: SegmentStream::Video(VideoStream::Video),
                    start: 2_399_040_000,
                    duration: 423_360_000,
                    reasons: vec!["ai-image".into()],
                },
                Segment {
                    stream: SegmentStream::Audio(0),
                    start: 987_840_000,
                    duration: 1_411_200_000,
                    reasons: vec!["ai-voice".into()],
                },
            ]
        );
    }

    #[test]
    fn imported_synthetic_media_require_the_confirming_name() {
        let encoded = vec!["ai-image".to_owned()];
        for name in ["", "   "] {
            assert!(
                recording_provenance(Provenance::default(), name, &b1(), &encoded, B1_DURATION)
                    .is_err()
            );
        }
    }

    /// A file marked for a reason no segment accounts for, or segments that do
    /// not fit the file, leave a statement about the whole recording.
    #[test]
    fn unaccounted_marking_widens_the_statement_to_the_whole_recording() {
        let encoded = vec!["ai-image".to_owned(), "ai-music".to_owned()];
        let result =
            recording_provenance(Provenance::default(), "A", &b1(), &encoded, B1_DURATION).unwrap();
        assert_eq!(result.segments, None);
        assert_eq!(result.reasons, ["ai-image", "ai-music", "ai-voice"]);
        let result =
            recording_provenance(Provenance::default(), "A", &b1(), &[], 2_000_000_000).unwrap();
        assert_eq!(result.segments, None);
        assert_eq!(result.reasons, ["ai-image", "ai-voice"]);
    }
}
