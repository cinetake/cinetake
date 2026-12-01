//! LUT-specific wrapper over the unchanged approved local resource policy.
use super::*;
pub(in crate::automation) const MAX_LUT_BYTES: usize = 16 * 1024 * 1024;
pub(in crate::automation) struct LutCandidate {
    inner: Candidate,
    bytes: u64,
}
pub(in crate::automation) struct ReadCandidate {
    pub approved: std::sync::Arc<Approved>,
    file: File,
    bytes: u64,
}
impl LutCandidate {
    pub fn new(path: PathBuf) -> io::Result<Self> {
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("cube"))
        {
            return Err(invalid("choose exactly one .cube LUT"));
        }
        let mut inner = Candidate::media(vec![path])?;
        let Candidate::Media(value) = &mut inner else {
            unreachable!()
        };
        let resource = &mut value.resources[0];
        let bytes = resource.pin.observed.bytes;
        if bytes > MAX_LUT_BYTES as u64 {
            return Err(invalid("LUT exceeds the 16 MiB input limit"));
        }
        resource.labels = BTreeSet::from(["visual-fx-lut"]);
        Ok(Self { inner, bytes })
    }
    pub fn display(&self) -> String {
        self.inner.display().join("\n")
    }
    pub fn approve(self) -> io::Result<ReadCandidate> {
        let Candidate::Media(value) = &self.inner else {
            unreachable!()
        };
        // Prepare the read handle before registration: all later errors retain Approved.
        let file = value.resources[0].pin.file.try_clone()?;
        let approved = self.inner.approve()?;
        Ok(ReadCandidate {
            approved: std::sync::Arc::new(approved),
            file,
            bytes: self.bytes,
        })
    }
}
impl ReadCandidate {
    pub fn read(
        mut self,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<ct_engine::lut::CubeLut, String> {
        use std::sync::atomic::Ordering;
        (|| {
            if stop.load(Ordering::Acquire) {
                return Err("cancelled".into());
            }
            self.approved
                .validate()
                .map_err(|_| "approved LUT observation changed".to_owned())?;
            let mut bytes = Vec::new();
            (&mut self.file)
                .take(MAX_LUT_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| "could not read approved LUT".to_owned())?;
            if bytes.len() > MAX_LUT_BYTES || bytes.len() as u64 != self.bytes {
                return Err("LUT did not match its complete bounded file".into());
            }
            let text = String::from_utf8(bytes).map_err(|_| "LUT must be UTF-8".to_owned())?;
            let parsed = ct_engine::lut::parse(&text)
                .map_err(|_| "LUT is not a supported finite 3D cube of size2..65".to_owned())?;
            self.approved
                .validate()
                .map_err(|_| "approved LUT observation changed".to_owned())?;
            if stop.load(Ordering::Acquire) {
                return Err("cancelled".into());
            }
            Ok(parsed)
        })()
    }
}
#[cfg(all(test, windows))]
#[path = "approved_lut/tests.rs"]
mod tests;
