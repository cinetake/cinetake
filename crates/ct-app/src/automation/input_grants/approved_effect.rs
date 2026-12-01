//! A bounded .ctfx declaration over the unchanged local input pinning policy.
//! Choose authorizes pure parsing only. Native registration starts at final Approve.
use super::*;
use ct_model::custom_color::{CustomColorPackage, MAX_PACKAGE_BYTES};
use std::sync::atomic::{AtomicBool, Ordering};
pub(in crate::automation) struct EffectCandidate {
    inner: Candidate,
    bytes: u64,
}
impl EffectCandidate {
    pub fn new(path: PathBuf) -> io::Result<Self> {
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("ctfx"))
        {
            return Err(invalid("choose exactly one .ctfx package"));
        }
        let mut inner = Candidate::media(vec![path])?;
        let Candidate::Media(value) = &mut inner else {
            unreachable!()
        };
        let resource = &mut value.resources[0];
        let bytes = resource.pin.observed.bytes;
        if bytes > MAX_PACKAGE_BYTES as u64 {
            return Err(invalid("effect package exceeds the 16 KiB input limit"));
        }
        resource.labels = BTreeSet::from(["custom-color-title"]);
        Ok(Self { inner, bytes })
    }
    pub fn display(&self) -> String {
        self.inner.display().join("\n")
    }
    fn pin(&self) -> &PinnedFile {
        let Candidate::Media(value) = &self.inner else {
            unreachable!()
        };
        &value.resources[0].pin
    }
    pub fn prepare(&self, stop: &AtomicBool) -> Result<CustomColorPackage, String> {
        if stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        self.pin()
            .validate()
            .map_err(|_| "effect package observation changed".to_owned())?;
        // Only this one worker reads the unregistered candidate; no source discovery.
        let file = self
            .pin()
            .file
            .try_clone()
            .map_err(|_| "could not read selected package".to_owned())?;
        let mut bytes = Vec::new();
        file.take(MAX_PACKAGE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "could not read selected package".to_owned())?;
        if bytes.len() > MAX_PACKAGE_BYTES || bytes.len() as u64 != self.bytes {
            return Err("package did not match its complete bounded file".into());
        }
        std::str::from_utf8(&bytes).map_err(|_| "effect package must be UTF-8".to_owned())?;
        let package = CustomColorPackage::parse(&bytes)
            .map_err(|_| "invalid custom-color package declaration".to_owned())?;
        self.pin()
            .validate()
            .map_err(|_| "effect package observation changed".to_owned())?;
        if stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        Ok(package)
    }
    pub fn approve(self) -> io::Result<Approved> {
        self.inner.approve()
    }
}
#[cfg(all(test, windows))]
#[path = "approved_effect/tests.rs"]
mod tests;
