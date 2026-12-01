use super::{archive, controller::Form, manifest::*, prepare::Prepared, store};
use std::{
    io::{self, Seek, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

/// The encoded artifact is authoritative for a generator disclosure, including
/// when the render store supplies a previously audited version.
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
    let provenance = render_provenance(provenance, &ready.presentation.synthetic_reasons);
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
    let mut media = ready.artifact.metadata().clone();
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
}
