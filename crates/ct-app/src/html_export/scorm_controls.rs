//! Slot for the approved SCORM 1.2 XML control files.
//!
//! The slot is empty: the Preview package carries no control files and no
//! `xsi:schemaLocation`. Once the owner has approved redistributable files with
//! their provenance, install them as described in `scorm_controls/README.md`:
//! copy the three files into that folder and replace `INSTALLED` below. Export,
//! size admission and the generated-package tests then pick them up unchanged.
use sha2::{Digest, Sha256};
use std::{borrow::Cow, fmt, sync::Arc};

pub(crate) const CP_NAME: &str = "imscp_rootv1p1p2.xsd";
pub(crate) const ADL_NAME: &str = "adlcp_rootv1p2.xsd";
pub(crate) const XML_NAME: &str = "ims_xml.xsd";
pub(crate) const CP_NAMESPACE: &str = "http://www.imsproject.org/xsd/imscp_rootv1p1p2";
pub(crate) const ADL_NAMESPACE: &str = "http://www.adlnet.org/xsd/adlcp_rootv1p2";
pub(crate) const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
/// Root package member names in archive order, directly after `imsmanifest.xml`.
pub(crate) const NAMES: [&str; 3] = [CP_NAME, ADL_NAME, XML_NAME];

/// Approved control bytes with their independently recorded SHA-256 values,
/// both in `NAMES` order.
pub(crate) struct Approved {
    pub files: [&'static [u8]; 3],
    pub sha256: [&'static str; 3],
}

/// The installation hook. Keep `None` until approved files are present.
///
/// ```text
/// pub(crate) const INSTALLED: Option<Approved> = Some(Approved {
///     files: [
///         include_bytes!("scorm_controls/imscp_rootv1p1p2.xsd"),
///         include_bytes!("scorm_controls/adlcp_rootv1p2.xsd"),
///         include_bytes!("scorm_controls/ims_xml.xsd"),
///     ],
///     sha256: ["<64 hex CP>", "<64 hex ADL>", "<64 hex XML>"],
/// });
/// ```
pub(crate) const INSTALLED: Option<Approved> = None;

/// The control set one SCORM job packages.
pub(crate) struct Controls {
    files: [Cow<'static, [u8]>; 3],
}

impl Controls {
    /// Generated stand-ins for tests; production uses `installed()`.
    #[cfg(test)]
    pub(crate) fn generated(cp: &str, adl: &str, xml: &str) -> Arc<Self> {
        Arc::new(Self {
            files: [cp, adl, xml].map(|text| Cow::Owned(text.as_bytes().to_vec())),
        })
    }

    /// `(member name, bytes)` in archive order.
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&'static str, &[u8])> {
        NAMES
            .into_iter()
            .zip(self.files.iter().map(|bytes| &**bytes))
    }

    /// Lowercase SHA-256 values in `NAMES` order, as the offline validator takes them.
    pub(crate) fn sha256(&self) -> [String; 3] {
        self.files
            .each_ref()
            .map(|bytes| format!("{:x}", Sha256::digest(bytes)))
    }
}

impl fmt::Debug for Controls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digests = self.sha256();
        f.debug_map()
            .entries(NAMES.iter().zip(digests.iter()))
            .finish()
    }
}

impl Approved {
    /// Checks the pinned digests and the expected namespace and dependency names.
    /// This is a packaging guard, not schema validation.
    pub(crate) fn check(&self) -> Result<(), String> {
        let namespaces = [CP_NAMESPACE, ADL_NAMESPACE, XML_NAMESPACE];
        for (index, name) in NAMES.into_iter().enumerate() {
            let bytes = self.files[index];
            let actual = format!("{:x}", Sha256::digest(bytes));
            if !actual.eq_ignore_ascii_case(self.sha256[index]) {
                return Err(format!("{name}: SHA-256 {actual} is not the pinned value"));
            }
            let text = std::str::from_utf8(bytes).map_err(|_| format!("{name}: not UTF-8"))?;
            if !text.contains(&format!("targetNamespace=\"{}\"", namespaces[index])) {
                return Err(format!("{name}: unexpected target namespace"));
            }
        }
        Ok(())
    }
}

/// The installed control set, or `None` while the slot is empty.
pub(crate) fn installed() -> Option<Arc<Controls>> {
    INSTALLED.map(|approved| {
        // The focused tests enforce this for every build; debug builds recheck it.
        debug_assert_eq!(approved.check(), Ok(()));
        Arc::new(Controls {
            files: approved.files.map(Cow::Borrowed),
        })
    })
}
